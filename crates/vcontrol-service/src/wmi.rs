//! WMI client (`root\cimv2` and `root\wmi:hpqBIntM`) running on a dedicated
//! COM worker thread with strict per-call timeouts.
//!
//! Safety invariants:
//! - Opcode `0x2E` (`SetFanLevel`) is NEVER sent with 0 RPM or outside
//!   `control::MIN_MANUAL_RPM..=MAX_MANUAL_RPM`; validated at the WMI layer
//!   itself in addition to controller clamping.
//! - System identity queries exclude serial numbers, user names, and host names.
//! - No EC access, no kernel driver, no undervolt.
//!
//! Protocol references (used as specification only; see `docs/SERVICE.md`):
//! - HP `hpqBIntM` mailbox (`SECU` signature, `0x20008`, `0x20009`, `0x00001`/`0x00002`)
//!   documented by OmenMon, Linux `hp-wmi.c`, OmenCore, and `omen-rs`.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::json;
use vcontrol_core::control::{
    FAN_COUNT, GpuPower, Keyboard, MAX_MANUAL_RPM, MIN_MANUAL_RPM, MuxMode,
};
use vcontrol_core::protocol::ThermalMode;
use vcontrol_core::wmi_lock::WmiLock;
use windows::core::{BSTR, IUnknown, Interface, VARIANT};
use windows::Win32::Foundation::RPC_E_TOO_LATE;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoInitializeSecurity, CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    InitVariantFromBuffer, VariantGetElementCount, VariantToBuffer, VariantToUInt32,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE, WbemLocator,
};

use crate::security::is_elevated;
use crate::thermal::{FanTableBounds, MuxWriteResult, ThermalHardware};

const WMI_CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// HP WMI BIOS mailbox command groups (`hpqBDataIn.Command`).
pub const HP_CMD_READ: i32 = 0x00001;
pub const HP_CMD_WRITE: i32 = 0x00002;
pub const HP_CMD_GROUP_THERMAL: i32 = 0x20008;
pub const HP_CMD_GROUP_KEYBOARD: i32 = 0x20009;

/// Opcodes under `HP_CMD_GROUP_THERMAL` (`0x20008`).
pub const OPCODE_GET_FAN_COUNT: u32 = 0x10;
pub const OPCODE_SET_BIOS_CONTROL: u32 = 0x1A;
pub const OPCODE_GET_GPU_POWER: u32 = 0x21;
pub const OPCODE_SET_GPU_POWER: u32 = 0x22;
pub const OPCODE_GET_TEMP: u32 = 0x23;
pub const OPCODE_SET_MAX_FAN: u32 = 0x27;
pub const OPCODE_GET_SYSTEM_DESIGN_DATA: u32 = 0x28;
pub const OPCODE_GET_FAN_LEVEL: u32 = 0x2D;
pub const OPCODE_SET_FAN_LEVEL: u32 = 0x2E;
pub const OPCODE_GET_FAN_TABLE: u32 = 0x2F;
pub const OPCODE_GPU_MODE: u32 = 0x52;

/// Opcodes under `HP_CMD_GROUP_KEYBOARD` (`0x20009`).
pub const OPCODE_KBD_GET_TYPE: u32 = 0x01;
pub const OPCODE_KBD_GET_COLOR_TABLE: u32 = 0x02;
pub const OPCODE_KBD_SET_COLOR_TABLE: u32 = 0x03;
pub const OPCODE_KBD_GET_BACKLIGHT: u32 = 0x04;
pub const OPCODE_KBD_SET_BACKLIGHT: u32 = 0x05;

/// HP 4-zone RGB color table layout (128-byte buffer; 4 zones x 3 RGB bytes at offset 25).
pub const KBD_COLOR_TABLE_LEN: usize = 128;
pub const KBD_COLOR_OFFSET: usize = 25;
pub const KBD_BACKLIGHT_ON: u8 = 0xE4;
pub const KBD_BACKLIGHT_OFF: u8 = 0x64;

/// Default GPU thermal ceiling written with `0x22` when `0x21` does not provide one (87 C).
pub const DEFAULT_GPU_PEAK_TEMP_C: u8 = 0x57;
/// HP WMI return code indicating accepted-pending-reboot (e.g. MUX mode change).
pub const HPWMI_RET_REBOOT_REQUIRED: u32 = 6;

const MIN_FAN_LEVEL_BYTE: u8 = (MIN_MANUAL_RPM / 100) as u8;
const MAX_FAN_LEVEL_BYTE: u8 = (MAX_MANUAL_RPM / 100) as u8;

#[derive(Debug, Clone, Default)]
pub struct SystemIdentity {
    pub board_id: String,
    pub board_version: String,
    pub bios_version: String,
    pub manufacturer: String,
    pub model: String,
}

#[derive(Debug, Clone)]
pub struct HpqBiosReply {
    pub return_code: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemDesignData {
    pub thermal_policy_version: u8,
    pub software_fan_control: Option<bool>,
}

impl Default for SystemDesignData {
    fn default() -> Self {
        Self {
            thermal_policy_version: 1,
            software_fan_control: None,
        }
    }
}

/// Hard safety validator for `0x2E` (`SetFanLevel`) payloads.
/// Rejects zero RPM or anything outside `MIN_MANUAL_RPM..=MAX_MANUAL_RPM`.
pub fn validate_0x2e_payload(payload: &[u8]) -> Result<(), String> {
    if payload.len() < FAN_COUNT {
        return Err(format!(
            "0x2E payload too short ({} bytes, need at least {FAN_COUNT})",
            payload.len()
        ));
    }
    for (idx, &level) in payload.iter().take(FAN_COUNT).enumerate() {
        if level == 0 {
            return Err(format!(
                "refusing 0x2E write: fan {idx} level is 0 (zero RPM write is forbidden)"
            ));
        }
        if !(MIN_FAN_LEVEL_BYTE..=MAX_FAN_LEVEL_BYTE).contains(&level) {
            return Err(format!(
                "refusing 0x2E write: fan {idx} level {} ({} RPM) outside {MIN_MANUAL_RPM}..={MAX_MANUAL_RPM}",
                level,
                u32::from(level) * 100
            ));
        }
    }
    Ok(())
}

/// Converts target RPM to HP `0x2E` level byte (hundreds of RPM), rounded to nearest 100
/// and strictly clamped inside `MIN_MANUAL_RPM..=MAX_MANUAL_RPM`.
pub fn rpm_to_level_byte(rpm: u32) -> Result<u8, String> {
    if !(MIN_MANUAL_RPM..=MAX_MANUAL_RPM).contains(&rpm) {
        return Err(format!(
            "RPM {rpm} outside safe range {MIN_MANUAL_RPM}..={MAX_MANUAL_RPM}"
        ));
    }
    let level = ((rpm + 50) / 100) as u8;
    let clamped = level.clamp(MIN_FAN_LEVEL_BYTE, MAX_FAN_LEVEL_BYTE);
    if clamped == 0 {
        return Err("computed fan level byte was 0".into());
    }
    Ok(clamped)
}

/// Parses HP BIOS `0x2F` (`GetFanTable`) 128-byte reply defensively to obtain
/// per-fan min/max RPM bounds, intersected with `MIN_MANUAL_RPM..=MAX_MANUAL_RPM`.
pub fn parse_fan_table_0x2f(data: &[u8]) -> FanTableBounds {
    let default = FanTableBounds::default();
    if data.len() < 4 {
        return default;
    }

    // Two common community-documented layouts across HP BIOS generations:
    // A: [fan_count (1..=2), entry_count (2..=max), entries: (fan0, fan1, noise_db/step)...]
    //    (e.g. HP Victus 8BD4 BIOS F.32 returns 128 bytes: fan_count=2, entry_count=42 -> 2 + 42*3 = 128)
    // B: [entry_count (2..=max), entries: (fan0, fan1, noise_db/step)...]
    let max_entries_a = (data.len().saturating_sub(2)) / 3;
    let max_entries_b = (data.len().saturating_sub(1)) / 3;
    let (start, count) = if (1..=2).contains(&data[0])
        && data[1] >= 2
        && usize::from(data[1]) <= max_entries_a
    {
        (2usize, usize::from(data[1]))
    } else if data[0] >= 2 && usize::from(data[0]) <= max_entries_b {
        (1usize, usize::from(data[0]))
    } else {
        return default;
    };

    let mut min_seen = [u32::MAX; FAN_COUNT];
    let mut max_seen = [0u32; FAN_COUNT];
    let mut found_any = [false; FAN_COUNT];

    for i in 0..count {
        let base = start + i * 3;
        if base + 2 > data.len() {
            break;
        }
        for fan_idx in 0..FAN_COUNT {
            let level = data[base + fan_idx];
            // Plausible non-zero HP fan speed levels in hundreds of RPM (1000..=7500).
            if (10..=75).contains(&level) {
                let rpm = u32::from(level) * 100;
                min_seen[fan_idx] = min_seen[fan_idx].min(rpm);
                max_seen[fan_idx] = max_seen[fan_idx].max(rpm);
                found_any[fan_idx] = true;
            }
        }
    }

    if !found_any.iter().all(|&ok| ok) {
        return default;
    }

    let mut min_rpm = [MIN_MANUAL_RPM; FAN_COUNT];
    let mut max_rpm = [MAX_MANUAL_RPM; FAN_COUNT];
    for i in 0..FAN_COUNT {
        min_rpm[i] = min_seen[i].clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM);
        max_rpm[i] = max_seen[i].clamp(min_rpm[i], MAX_MANUAL_RPM);
        // Reject degenerate/corrupted bounds (e.g. single-point range like 2000..=2000).
        if max_rpm[i] < min_rpm[i].saturating_add(500) {
            return default;
        }
    }

    FanTableBounds {
        min_rpm,
        max_rpm,
        from_bios: true,
    }
}

pub fn parse_system_design_0x28(data: &[u8]) -> SystemDesignData {
    if data.len() < 5 {
        return SystemDesignData::default();
    }
    SystemDesignData {
        thermal_policy_version: data[3],
        software_fan_control: Some((data[4] & 0x01) != 0),
    }
}

pub fn parse_gpu_power_0x21(data: &[u8]) -> Option<(GpuPower, u8)> {
    if data.len() < 4 {
        return None;
    }
    let ctgp = data[0] != 0;
    let ppab = data[1] != 0;
    let level = match (ctgp, ppab) {
        (true, true) => GpuPower::Boost,
        (true, false) => GpuPower::Extra,
        (false, _) => GpuPower::Base,
    };
    let peak = if (60..=100).contains(&data[3]) {
        data[3]
    } else {
        DEFAULT_GPU_PEAK_TEMP_C
    };
    Some((level, peak))
}

pub fn encode_gpu_power_0x22(level: GpuPower, peak_temp_c: u8) -> [u8; 4] {
    let safe_peak = if (60..=100).contains(&peak_temp_c) {
        peak_temp_c
    } else {
        DEFAULT_GPU_PEAK_TEMP_C
    };
    match level {
        GpuPower::Base => [0x00, 0x00, 0x01, safe_peak],
        GpuPower::Extra => [0x01, 0x00, 0x01, safe_peak],
        GpuPower::Boost => [0x01, 0x01, 0x01, safe_peak],
    }
}

pub fn parse_keyboard_color_table(data: &[u8]) -> Option<[[u8; 3]; 4]> {
    if data.len() < KBD_COLOR_OFFSET + 12 {
        return None;
    }
    let mut zones = [[0u8; 3]; 4];
    for (i, zone) in zones.iter_mut().enumerate() {
        let base = KBD_COLOR_OFFSET + i * 3;
        *zone = [data[base], data[base + 1], data[base + 2]];
    }
    Some(zones)
}

pub fn patch_keyboard_color_table(base: &[u8], zones: [[u8; 3]; 4]) -> Vec<u8> {
    let mut buf = vec![0u8; KBD_COLOR_TABLE_LEN];
    let copy_len = base.len().min(KBD_COLOR_TABLE_LEN);
    buf[..copy_len].copy_from_slice(&base[..copy_len]);
    for (i, rgb) in zones.iter().enumerate() {
        let off = KBD_COLOR_OFFSET + i * 3;
        buf[off] = rgb[0];
        buf[off + 1] = rgb[1];
        buf[off + 2] = rgb[2];
    }
    buf
}

pub fn parse_mux_mode_byte(byte: u8) -> Option<MuxMode> {
    match byte & 0x7F {
        0x00 | 0x02 => Some(MuxMode::Hybrid),
        0x01 => Some(MuxMode::Discrete),
        _ => None,
    }
}

enum WorkerCmd {
    LockUntilShutdown(mpsc::Sender<Result<(), String>>),
    ReadIdentity(mpsc::Sender<Result<SystemIdentity, String>>),
    ReadProcessWorkingSet {
        pid: u32,
        reply: mpsc::Sender<u64>,
    },
    ReadAcpiCpuTemp(mpsc::Sender<Option<u32>>),
    BiosCall {
        command: i32,
        opcode: u32,
        payload: Vec<u8>,
        reply: mpsc::Sender<Result<HpqBiosReply, String>>,
    },
    ProbeReadOnly(mpsc::Sender<serde_json::Value>),
    Shutdown,
}

/// Handle to the dedicated WMI COM worker thread.
#[derive(Clone)]
pub struct WmiWorker {
    tx: mpsc::Sender<WorkerCmd>,
}

impl WmiWorker {
    /// Hold the lock on the COM thread for the entire offline handback,
    /// including verification reads, retries and any timed-out WMI work.
    pub fn lock_until_shutdown(&self) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(WorkerCmd::LockUntilShutdown(tx))
            .map_err(|_| "WMI worker closed".to_string())?;
        rx.recv_timeout(WMI_CALL_TIMEOUT).map_err(|_| "WMI lock timed out".to_string())?
    }

    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<WorkerCmd>();
        thread::Builder::new()
            .name("vcontrol-wmi-worker".into())
            .spawn(move || worker_loop(rx))
            .expect("failed to spawn WMI worker thread");
        Self { tx }
    }

    pub fn read_system_identity(&self) -> Result<SystemIdentity, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WorkerCmd::ReadIdentity(reply_tx))
            .map_err(|_| "WMI worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(WMI_CALL_TIMEOUT)
            .map_err(|_| "WMI system identity query timed out".to_string())?
    }

    pub fn read_process_working_set(&self, pid: u32) -> u64 {
        if pid == 0 {
            return 0;
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        if self
            .tx
            .send(WorkerCmd::ReadProcessWorkingSet {
                pid,
                reply: reply_tx,
            })
            .is_err()
        {
            return 0;
        }
        reply_rx.recv_timeout(WMI_CALL_TIMEOUT).unwrap_or(0)
    }

    pub fn read_acpi_cpu_temp(&self) -> Option<u32> {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(WorkerCmd::ReadAcpiCpuTemp(reply_tx)).is_err() {
            return None;
        }
        reply_rx.recv_timeout(WMI_CALL_TIMEOUT).ok().flatten()
    }

    pub fn bios_call_cmd(
        &self,
        command: i32,
        opcode: u32,
        payload: Vec<u8>,
    ) -> Result<HpqBiosReply, String> {
        if command == HP_CMD_GROUP_THERMAL && opcode == OPCODE_SET_FAN_LEVEL {
            validate_0x2e_payload(&payload)?;
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WorkerCmd::BiosCall {
                command,
                opcode,
                payload,
                reply: reply_tx,
            })
            .map_err(|_| "WMI worker channel closed".to_string())?;
        reply_rx
            .recv_timeout(WMI_CALL_TIMEOUT)
            .map_err(|_| format!("WMI hpqBIntM call (cmd=0x{command:X}, op=0x{opcode:02X}) timed out"))?
    }

    pub fn bios_call(&self, opcode: u32, payload: Vec<u8>) -> Result<HpqBiosReply, String> {
        self.bios_call_cmd(HP_CMD_GROUP_THERMAL, opcode, payload)
    }

    pub fn probe_readonly(&self) -> serde_json::Value {
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(WorkerCmd::ProbeReadOnly(reply_tx)).is_err() {
            return json!({ "error": "WMI worker unavailable" });
        }
        reply_rx
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| json!({ "error": "WMI read-only probe timed out" }))
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WorkerCmd::Shutdown);
    }

    fn thermal_policy_version(&self) -> u8 {
        self.bios_call(OPCODE_GET_SYSTEM_DESIGN_DATA, vec![0; 4])
            .ok()
            .filter(|r| r.return_code == 0)
            .map(|r| parse_system_design_0x28(&r.data).thermal_policy_version)
            .unwrap_or(1)
    }
}

impl vcontrol_core::handback::HandbackBackend for WmiWorker {
    fn handback_call(&self, opcode: u32, payload: [u8; 4]) -> Result<Vec<u8>, String> {
        let reply = self.bios_call(opcode, payload.to_vec())?;
        if reply.return_code != 0 {
            return Err(format!(
                "0x{opcode:02X} returned code {}",
                reply.return_code
            ));
        }
        Ok(reply.data)
    }
}

impl ThermalHardware for WmiWorker {
    fn read_fan_rpm(&self) -> Result<Vec<u32>, String> {
        let reply = self.bios_call(OPCODE_GET_FAN_LEVEL, vec![0; 4])?;
        if reply.return_code != 0 {
            return Err(format!("0x2D returned code {}", reply.return_code));
        }
        // HP Victus/OMEN 0x2D returns fan speed units (hundreds of RPM) in bytes 0..2.
        let mut rpms = Vec::new();
        for &b in reply.data.iter().take(FAN_COUNT) {
            if b <= 100 {
                rpms.push(u32::from(b) * 100);
            }
        }
        Ok(rpms)
    }

    fn read_fan_table(&self) -> Result<FanTableBounds, String> {
        let reply = self.bios_call(OPCODE_GET_FAN_TABLE, vec![0; 4])?;
        if reply.return_code != 0 {
            return Err(format!("0x2F returned code {}", reply.return_code));
        }
        Ok(parse_fan_table_0x2f(&reply.data))
    }

    fn read_cpu_temp_c(&self) -> Result<Option<u32>, String> {
        // Neither driverless source is confirmed to be the CPU die on every
        // board, so the override uses whichever reads hotter.
        let bios = self
            .bios_call(OPCODE_GET_TEMP, vec![0; 4])
            .ok()
            .filter(|r| r.return_code == 0)
            .and_then(|r| r.data.first().copied())
            .filter(|t| (1..=120).contains(t))
            .map(u32::from);
        Ok(bios.max(self.read_acpi_cpu_temp()))
    }

    fn read_thermal_mode(&self) -> Result<Option<ThermalMode>, String> {
        let reply = self.bios_call(OPCODE_GET_SYSTEM_DESIGN_DATA, vec![0; 4])?;
        if reply.return_code != 0 || reply.data.is_empty() {
            return Ok(None);
        }
        let mode = match reply.data[0] {
            0x00 | 0x30 => Some(ThermalMode::Auto),
            0x01 | 0x31 => Some(ThermalMode::Performance),
            0x02 => Some(ThermalMode::Max),
            _ => None,
        };
        Ok(mode)
    }

    fn set_max_fan(&self, enabled: bool) -> Result<(), String> {
        let payload = vec![u8::from(enabled), 0, 0, 0];
        let reply = self.bios_call(OPCODE_SET_MAX_FAN, payload)?;
        if reply.return_code != 0 {
            return Err(format!(
                "0x27 (set_max_fan) returned code {}",
                reply.return_code
            ));
        }
        Ok(())
    }

    fn set_thermal_policy(&self, mode: ThermalMode) -> Result<(), String> {
        let v = self.thermal_policy_version();
        let policy_byte = match (v, mode) {
            (0, ThermalMode::Performance) => 0x01,
            (0, _) => 0x00,
            (_, ThermalMode::Performance) => 0x31,
            (_, _) => 0x30,
        };
        let payload = vec![0xFF, policy_byte, 0x00, 0x00];
        let reply = self.bios_call(OPCODE_SET_BIOS_CONTROL, payload)?;
        if reply.return_code != 0 {
            return Err(format!(
                "0x1A (set_thermal_policy={policy_byte:#04x}) returned code {}",
                reply.return_code
            ));
        }
        Ok(())
    }

    fn set_fan_rpm(&self, rpm: [u32; FAN_COUNT]) -> Result<(), String> {
        let b0 = rpm_to_level_byte(rpm[0])?;
        let b1 = rpm_to_level_byte(rpm[1])?;
        // Pre-query 0x10 (GetFanCount) as documented for some 2023+ HP boards so the
        // firmware accepts 0x2E without silently dropping the write.
        let _ = self.bios_call(OPCODE_GET_FAN_COUNT, vec![0; 4]);
        let payload = vec![b0, b1, 0x00, 0x00];
        let reply = self.bios_call(OPCODE_SET_FAN_LEVEL, payload)?;
        if reply.return_code != 0 {
            return Err(format!(
                "0x2E (set_fan_rpm=[{},{}]) returned code {}",
                rpm[0], rpm[1], reply.return_code
            ));
        }
        Ok(())
    }

    fn read_gpu_power(&self) -> Result<Option<(GpuPower, u8)>, String> {
        let reply = self.bios_call(OPCODE_GET_GPU_POWER, vec![0; 4])?;
        if reply.return_code != 0 {
            return Err(format!("0x21 returned code {}", reply.return_code));
        }
        Ok(parse_gpu_power_0x21(&reply.data))
    }

    fn set_gpu_power(&self, level: GpuPower, peak_temp_c: u8) -> Result<(), String> {
        let payload = encode_gpu_power_0x22(level, peak_temp_c).to_vec();
        let reply = self.bios_call(OPCODE_SET_GPU_POWER, payload)?;
        if reply.return_code != 0 {
            return Err(format!(
                "0x22 (set_gpu_power={level:?}) returned code {}",
                reply.return_code
            ));
        }
        Ok(())
    }

    fn read_keyboard(&self) -> Result<Option<Keyboard>, String> {
        let bl = self.bios_call_cmd(HP_CMD_GROUP_KEYBOARD, OPCODE_KBD_GET_BACKLIGHT, vec![0; 4])?;
        if bl.return_code != 0 || bl.data.is_empty() {
            return Ok(None);
        }
        let on = (bl.data[0] & 0x80) != 0;
        let tbl = self.bios_call_cmd(HP_CMD_GROUP_KEYBOARD, OPCODE_KBD_GET_COLOR_TABLE, vec![0; 4])?;
        let zones = if tbl.return_code == 0 {
            parse_keyboard_color_table(&tbl.data).unwrap_or_default()
        } else {
            [[0; 3]; 4]
        };
        Ok(Some(Keyboard { on, zones }))
    }

    fn set_keyboard(&self, keyboard: Keyboard) -> Result<(), String> {
        // Read-modify-write the 128-byte color table so board-specific header bytes are preserved.
        let existing = self
            .bios_call_cmd(HP_CMD_GROUP_KEYBOARD, OPCODE_KBD_GET_COLOR_TABLE, vec![0; 4])
            .ok()
            .filter(|r| r.return_code == 0)
            .map(|r| r.data)
            .unwrap_or_else(|| vec![0u8; KBD_COLOR_TABLE_LEN]);

        let patched = patch_keyboard_color_table(&existing, keyboard.zones);
        let color_reply =
            self.bios_call_cmd(HP_CMD_GROUP_KEYBOARD, OPCODE_KBD_SET_COLOR_TABLE, patched)?;
        if color_reply.return_code != 0 {
            return Err(format!(
                "0x20009:0x03 (set_color_table) returned code {}",
                color_reply.return_code
            ));
        }

        let bl_byte = if keyboard.on {
            KBD_BACKLIGHT_ON
        } else {
            KBD_BACKLIGHT_OFF
        };
        let bl_reply = self.bios_call_cmd(
            HP_CMD_GROUP_KEYBOARD,
            OPCODE_KBD_SET_BACKLIGHT,
            vec![bl_byte, 0, 0, 0],
        )?;
        if bl_reply.return_code != 0 {
            return Err(format!(
                "0x20009:0x05 (set_backlight) returned code {}",
                bl_reply.return_code
            ));
        }
        Ok(())
    }

    fn read_mux_mode(&self) -> Result<Option<MuxMode>, String> {
        // Try standard HP read command 0x00001 / 0x52 first, then 0x20008 / 0x52.
        for cmd in [HP_CMD_READ, HP_CMD_GROUP_THERMAL] {
            if let Ok(reply) = self.bios_call_cmd(cmd, OPCODE_GPU_MODE, vec![0; 4]) {
                if reply.return_code == 0 {
                    if let Some(&b) = reply.data.first() {
                        if let Some(m) = parse_mux_mode_byte(b) {
                            return Ok(Some(m));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    fn set_mux_mode(&self, mode: MuxMode) -> Result<MuxWriteResult, String> {
        let mode_byte = match mode {
            MuxMode::Hybrid => 0x00u8,
            MuxMode::Discrete => 0x01u8,
        };
        let reply = self.bios_call_cmd(HP_CMD_WRITE, OPCODE_GPU_MODE, vec![mode_byte, 0, 0, 0])?;
        if reply.return_code == 0 || reply.return_code == HPWMI_RET_REBOOT_REQUIRED {
            Ok(MuxWriteResult {
                reboot_required: true,
                return_code: reply.return_code,
            })
        } else {
            Err(format!(
                "0x00002:0x52 (set_mux_mode={mode:?}) returned code {}",
                reply.return_code
            ))
        }
    }
}

fn worker_loop(rx: mpsc::Receiver<WorkerCmd>) {
    // SAFETY: Standard COM initialization for this dedicated worker thread.
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    if com_ok {
        unsafe {
            let sec_res = CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            );
            if let Err(e) = sec_res {
                if e.code() != RPC_E_TOO_LATE {
                    // Proceed anyway; per-proxy blanket is set on each IWbemServices.
                }
            }
        }
    }

    let cimv2 = connect_wmi(r"root\cimv2").ok();
    let root_wmi = connect_wmi(r"root\wmi").ok();

    let mut exclusive = None;
    while let Ok(cmd) = rx.recv() {
        match cmd {
            WorkerCmd::LockUntilShutdown(reply) => {
                let _ = reply.send(WmiLock::acquire().map(|guard| exclusive = Some(guard)));
            }
            WorkerCmd::ReadIdentity(reply) => {
                let res = match cimv2.as_ref() {
                    Some(svc) => query_identity(svc),
                    None => Err("failed to connect to root\\cimv2".into()),
                };
                let _ = reply.send(res);
            }
            WorkerCmd::ReadProcessWorkingSet { pid, reply } => {
                let bytes = match cimv2.as_ref() {
                    Some(svc) => query_process_working_set(svc, pid),
                    None => 0,
                };
                let _ = reply.send(bytes);
            }
            WorkerCmd::ReadAcpiCpuTemp(reply) => {
                let temp = query_driverless_thermal_zone_c(root_wmi.as_ref(), cimv2.as_ref());
                let _ = reply.send(temp);
            }
            WorkerCmd::BiosCall {
                command,
                opcode,
                payload,
                reply,
            } => {
                let res = (|| {
                    if command == HP_CMD_GROUP_THERMAL && opcode == OPCODE_SET_FAN_LEVEL {
                        validate_0x2e_payload(&payload)?;
                    }
                    let svc = root_wmi.as_ref().ok_or("failed to connect to root\\wmi")?;
                    let _lock = exclusive.is_none().then(WmiLock::acquire).transpose()?;
                    exec_hpq_bios_int128(svc, command, opcode, &payload)
                })();
                let _ = reply.send(res);
            }
            WorkerCmd::ProbeReadOnly(reply) => {
                let report = run_readonly_wmi_probe(cimv2.as_ref(), root_wmi.as_ref());
                let _ = reply.send(report);
            }
            WorkerCmd::Shutdown => break,
        }
    }

    drop(root_wmi);
    drop(cimv2);
    if com_ok {
        // SAFETY: Matches `CoInitializeEx` on the same thread.
        unsafe {
            CoUninitialize();
        }
    }
}

pub(crate) fn connect_wmi(namespace: &str) -> Result<IWbemServices, String> {
    // SAFETY: COM is initialized on the calling thread.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("CoCreateInstance(WbemLocator) failed: {e}"))?;

        let services = locator
            .ConnectServer(
                &BSTR::from(namespace),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("ConnectServer({namespace}) failed: {e}"))?;

        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket({namespace}) failed: {e}"))?;

        Ok(services)
    }
}

fn query_single_row_props(
    svc: &IWbemServices,
    wql: &str,
    props: &[&str],
) -> Result<Vec<String>, String> {
    // SAFETY: `svc` is a valid WMI proxy on the current COM thread.
    unsafe {
        let enumerator = svc
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("ExecQuery({wql}) failed: {e}"))?;

        let mut objs = [None];
        let mut returned = 0u32;
        enumerator
            .Next(WBEM_INFINITE, &mut objs, &mut returned)
            .ok()
            .map_err(|e| format!("enumerator.Next({wql}) failed: {e}"))?;

        let Some(obj) = objs[0].take() else {
            return Ok(vec![String::new(); props.len()]);
        };

        let mut out = Vec::with_capacity(props.len());
        for prop in props {
            let wide: Vec<u16> = prop.encode_utf16().chain(std::iter::once(0)).collect();
            let mut val = VARIANT::default();
            if obj
                .Get(windows::core::PCWSTR(wide.as_ptr()), 0, &mut val, None, None)
                .is_ok()
            {
                let s = BSTR::try_from(&val)
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                out.push(s.trim().to_string());
            } else {
                out.push(String::new());
            }
        }
        Ok(out)
    }
}

fn query_all_u32_prop(svc: &IWbemServices, wql: &str, prop: &str) -> Vec<u32> {
    let mut values = Vec::new();
    unsafe {
        let Ok(enumerator) = svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(wql),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return values;
        };
        let wide: Vec<u16> = prop.encode_utf16().chain(std::iter::once(0)).collect();
        for _ in 0..16 {
            let mut objs = [None];
            let mut returned = 0u32;
            if enumerator.Next(1000, &mut objs, &mut returned).is_err() || returned == 0 {
                break;
            }
            if let Some(obj) = objs[0].take() {
                let mut val = VARIANT::default();
                if obj
                    .Get(windows::core::PCWSTR(wide.as_ptr()), 0, &mut val, None, None)
                    .is_ok()
                {
                    if let Ok(n) = VariantToUInt32(&val) {
                        values.push(n);
                    } else if let Ok(b) = BSTR::try_from(&val) {
                        if let Ok(n) = b.to_string().trim().parse::<u32>() {
                            values.push(n);
                        }
                    }
                }
            }
        }
    }
    values
}

fn query_acpi_thermal_zones_c(root_wmi: &IWbemServices) -> Vec<u32> {
    query_all_u32_prop(
        root_wmi,
        "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
        "CurrentTemperature",
    )
    .into_iter()
    .filter_map(|dk| {
        // Tenths of Kelvin -> Celsius
        let c = (dk / 10).checked_sub(273)?;
        (1..=120).contains(&c).then_some(c)
    })
    .collect()
}

fn query_perf_thermal_zones_c(cimv2: &IWbemServices) -> Vec<u32> {
    query_all_u32_prop(
        cimv2,
        "SELECT Temperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
        "Temperature",
    )
    .into_iter()
    .filter_map(|k| {
        let c = k.checked_sub(273)?;
        (1..=120).contains(&c).then_some(c)
    })
    .collect()
}

fn query_driverless_thermal_zone_c(
    root_wmi: Option<&IWbemServices>,
    cimv2: Option<&IWbemServices>,
) -> Option<u32> {
    if let Some(svc) = root_wmi {
        if let Some(max_c) = query_acpi_thermal_zones_c(svc).into_iter().max() {
            return Some(max_c);
        }
    }
    if let Some(svc) = cimv2 {
        if let Some(max_c) = query_perf_thermal_zones_c(svc).into_iter().max() {
            return Some(max_c);
        }
    }
    None
}

fn query_process_working_set(cimv2: &IWbemServices, pid: u32) -> u64 {
    let wql = format!("SELECT WorkingSetSize FROM Win32_Process WHERE ProcessId = {pid}");
    query_single_row_props(cimv2, &wql, &["WorkingSetSize"])
        .ok()
        .and_then(|v| v.first().cloned())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

fn query_identity(cimv2: &IWbemServices) -> Result<SystemIdentity, String> {
    // Explicitly query ONLY non-identifying hardware model/BIOS fields (no SerialNumber/Name/UserName).
    let baseboard = query_single_row_props(
        cimv2,
        "SELECT Product, Version FROM Win32_BaseBoard",
        &["Product", "Version"],
    )
    .unwrap_or_else(|_| vec![String::new(), String::new()]);

    let bios = query_single_row_props(
        cimv2,
        "SELECT SMBIOSBIOSVersion FROM Win32_BIOS",
        &["SMBIOSBIOSVersion"],
    )
    .unwrap_or_else(|_| vec![String::new()]);

    let cs = query_single_row_props(
        cimv2,
        "SELECT Manufacturer, Model FROM Win32_ComputerSystem",
        &["Manufacturer", "Model"],
    )
    .unwrap_or_else(|_| vec![String::new(), String::new()]);

    Ok(SystemIdentity {
        board_id: baseboard.first().cloned().unwrap_or_default(),
        board_version: baseboard.get(1).cloned().unwrap_or_default(),
        bios_version: bios.first().cloned().unwrap_or_default(),
        manufacturer: cs.first().cloned().unwrap_or_default(),
        model: cs.get(1).cloned().unwrap_or_default(),
    })
}

fn check_wmi_class_exists(svc: &IWbemServices, class_name: &str) -> bool {
    // SAFETY: Read-only schema check on `root\wmi`.
    unsafe {
        let mut obj: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from(class_name),
            Default::default(),
            None,
            Some(&mut obj),
            None,
        )
        .is_ok()
            && obj.is_some()
    }
}

fn find_hpqbintm_instance_path(svc: &IWbemServices) -> Result<BSTR, String> {
    unsafe {
        let enumerator = svc
            .CreateInstanceEnum(
                &BSTR::from("hpqBIntM"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("CreateInstanceEnum(hpqBIntM) failed: {e}"))?;

        let mut objs = [None];
        let mut returned = 0u32;
        enumerator
            .Next(2000, &mut objs, &mut returned)
            .ok()
            .map_err(|e| format!("hpqBIntM Next failed: {e}"))?;

        let Some(inst) = objs[0].take() else {
            return Err("no hpqBIntM instance found".into());
        };
        let mut path_var = VARIANT::default();
        let wide: Vec<u16> = "__PATH".encode_utf16().chain(std::iter::once(0)).collect();
        inst.Get(
            windows::core::PCWSTR(wide.as_ptr()),
            0,
            &mut path_var,
            None,
            None,
        )
        .map_err(|e| format!("failed to read hpqBIntM.__PATH: {e}"))?;
        BSTR::try_from(&path_var).map_err(|e| format!("hpqBIntM.__PATH is not a string: {e}"))
    }
}

fn exec_hpq_bios_int128(
    svc: &IWbemServices,
    command: i32,
    opcode: u32,
    payload: &[u8],
) -> Result<HpqBiosReply, String> {
    if command == HP_CMD_GROUP_THERMAL && opcode == OPCODE_SET_FAN_LEVEL {
        validate_0x2e_payload(payload)?;
    }

    unsafe {
        let inst_path = find_hpqbintm_instance_path(svc)?;

        let mut class_obj: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from("hpqBIntM"),
            Default::default(),
            None,
            Some(&mut class_obj),
            None,
        )
        .map_err(|e| format!("GetObject(hpqBIntM) failed: {e}"))?;
        let class_obj = class_obj.ok_or_else(|| "hpqBIntM class object missing".to_string())?;

        let mut in_sig: Option<IWbemClassObject> = None;
        class_obj
            .GetMethod(
                windows::core::w!("hpqBIOSInt128"),
                0,
                &mut in_sig,
                std::ptr::null_mut(),
            )
            .map_err(|e| format!("GetMethod(hpqBIOSInt128) failed: {e}"))?;
        let in_sig = in_sig.ok_or_else(|| "hpqBIOSInt128 input signature missing".to_string())?;
        let in_params = in_sig
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance(in_params) failed: {e}"))?;

        let mut data_in_class: Option<IWbemClassObject> = None;
        svc.GetObject(
            &BSTR::from("hpqBDataIn"),
            Default::default(),
            None,
            Some(&mut data_in_class),
            None,
        )
        .map_err(|e| format!("GetObject(hpqBDataIn) failed: {e}"))?;
        let data_in_class =
            data_in_class.ok_or_else(|| "hpqBDataIn class object missing".to_string())?;
        let data_in = data_in_class
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance(hpqBDataIn) failed: {e}"))?;

        let sign = InitVariantFromBuffer(b"SECU".as_ptr().cast(), 4)
            .map_err(|e| format!("InitVariantFromBuffer(Sign) failed: {e}"))?;
        data_in
            .Put(windows::core::w!("Sign"), 0, &sign, 0)
            .map_err(|e| format!("Put(Sign) failed: {e}"))?;

        let cmd_var = VARIANT::from(command);
        data_in
            .Put(windows::core::w!("Command"), 0, &cmd_var, 0)
            .map_err(|e| format!("Put(Command) failed: {e}"))?;

        let cmd_type_var = VARIANT::from(opcode as i32);
        data_in
            .Put(windows::core::w!("CommandType"), 0, &cmd_type_var, 0)
            .map_err(|e| format!("Put(CommandType) failed: {e}"))?;

        let effective_payload = if payload.is_empty() {
            &[0u8; 4][..]
        } else {
            payload
        };
        let size_var = VARIANT::from(effective_payload.len() as i32);
        data_in
            .Put(windows::core::w!("Size"), 0, &size_var, 0)
            .map_err(|e| format!("Put(Size) failed: {e}"))?;

        let data_var =
            InitVariantFromBuffer(effective_payload.as_ptr().cast(), effective_payload.len() as u32)
                .map_err(|e| format!("InitVariantFromBuffer(hpqBData) failed: {e}"))?;
        data_in
            .Put(windows::core::w!("hpqBData"), 0, &data_var, 0)
            .map_err(|e| format!("Put(hpqBData) failed: {e}"))?;

        let data_in_unk: IUnknown = data_in
            .cast()
            .map_err(|e| format!("cast IUnknown failed: {e}"))?;
        let in_data_var = VARIANT::from(data_in_unk);
        in_params
            .Put(windows::core::w!("InData"), 0, &in_data_var, 0)
            .map_err(|e| format!("Put(InData) failed: {e}"))?;

        let mut out_params: Option<IWbemClassObject> = None;
        svc.ExecMethod(
            &inst_path,
            &BSTR::from("hpqBIOSInt128"),
            Default::default(),
            None,
            &in_params,
            Some(&mut out_params),
            None,
        )
        .map_err(|e| format!("ExecMethod(hpqBIOSInt128, cmd=0x{command:X}, op=0x{opcode:02X}) failed: {e}"))?;

        let out_params =
            out_params.ok_or_else(|| "hpqBIOSInt128 returned null OutParams".to_string())?;
        let mut out_data_var = VARIANT::default();
        out_params
            .Get(windows::core::w!("OutData"), 0, &mut out_data_var, None, None)
            .map_err(|e| format!("Get(OutData) failed: {e}"))?;

        let out_unk = IUnknown::try_from(&out_data_var)
            .map_err(|e| format!("OutData is not IUnknown: {e}"))?;
        let out_obj: IWbemClassObject = out_unk
            .cast()
            .map_err(|e| format!("OutData cast to IWbemClassObject failed: {e}"))?;

        let mut rc_var = VARIANT::default();
        out_obj
            .Get(windows::core::w!("rwReturnCode"), 0, &mut rc_var, None, None)
            .map_err(|e| format!("Get(rwReturnCode) failed: {e}"))?;
        if rc_var.is_empty() {
            return Err("empty rwReturnCode".into());
        }
        let return_code =
            VariantToUInt32(&rc_var).map_err(|e| format!("invalid rwReturnCode: {e}"))?;

        let mut bytes_var = VARIANT::default();
        let mut data = Vec::new();
        if out_obj
            .Get(windows::core::w!("Data"), 0, &mut bytes_var, None, None)
            .is_ok()
        {
            let count = VariantGetElementCount(&bytes_var);
            if count > 0 && count <= 4096 {
                let mut buf = vec![0u8; count as usize];
                if VariantToBuffer(&bytes_var, buf.as_mut_ptr().cast(), count).is_ok() {
                    data = buf;
                }
            }
        }

        Ok(HpqBiosReply { return_code, data })
    }
}

fn format_hex_bytes(data: &[u8]) -> String {
    data.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn probe_bios_entry(svc: &IWbemServices, command: i32, opcode: u32) -> serde_json::Value {
    match exec_hpq_bios_int128(svc, command, opcode, &[0; 4]) {
        Ok(reply) => json!({
            "ok": true,
            "command": format!("0x{command:X}"),
            "opcode": format!("0x{opcode:02X}"),
            "return_code": reply.return_code,
            "data_len": reply.data.len(),
            "data_raw": reply.data,
            "data_hex": format_hex_bytes(&reply.data),
        }),
        Err(err) => json!({
            "ok": false,
            "command": format!("0x{command:X}"),
            "opcode": format!("0x{opcode:02X}"),
            "error": err,
        }),
    }
}

fn run_readonly_wmi_probe(
    cimv2: Option<&IWbemServices>,
    root_wmi: Option<&IWbemServices>,
) -> serde_json::Value {
    let elevated = is_elevated();

    let acpi_temps = root_wmi
        .map(query_acpi_thermal_zones_c)
        .unwrap_or_default();
    let perf_temps = cimv2.map(query_perf_thermal_zones_c).unwrap_or_default();

    let Some(svc) = root_wmi else {
        return json!({
            "elevated": elevated,
            "namespace_connected": false,
            "error": "could not connect to root\\wmi",
            "driverless_temp_fallback": {
                "msacpi_thermal_zones_c": acpi_temps,
                "perf_thermal_zones_c": perf_temps,
            }
        });
    };

    let class_names = [
        "hpqBIntM",
        "hpqBEvnt",
        "hpqBDataIn",
        "hpqBDataOut0",
        "hpqBDataOut4",
        "hpqBDataOut128",
        "hpqBDataOut1024",
        "hpqBDataOut4096",
        "MSAcpi_ThermalZoneTemperature",
    ];
    let mut classes = serde_json::Map::new();
    for name in class_names {
        classes.insert(name.into(), json!(check_wmi_class_exists(svc, name)));
    }

    // Core read-only BIOS replies (full raw bytes + decoded summaries).
    let mut reads = serde_json::Map::new();
    for (label, opcode) in [
        ("0x2D_get_fan_level", OPCODE_GET_FAN_LEVEL),
        ("0x2F_get_fan_table", OPCODE_GET_FAN_TABLE),
        ("0x28_get_system_design_data", OPCODE_GET_SYSTEM_DESIGN_DATA),
        ("0x23_get_temp", OPCODE_GET_TEMP),
    ] {
        let mut entry = probe_bios_entry(svc, HP_CMD_GROUP_THERMAL, opcode);
        if let Some(raw) = entry.get("data_raw").and_then(|v| v.as_array()) {
            let bytes: Vec<u8> = raw
                .iter()
                .filter_map(|n| n.as_u64().map(|v| v as u8))
                .collect();
            let rc = entry
                .get("return_code")
                .and_then(|v| v.as_u64())
                .unwrap_or(1);
            if rc == 0 {
                if let Some(map) = entry.as_object_mut() {
                    match opcode {
                        OPCODE_GET_FAN_LEVEL => {
                            let rpm: Vec<u32> = bytes
                                .iter()
                                .take(FAN_COUNT)
                                .filter(|&&b| b <= 100)
                                .map(|&b| u32::from(b) * 100)
                                .collect();
                            map.insert("decoded_rpm".into(), json!(rpm));
                        }
                        OPCODE_GET_FAN_TABLE => {
                            let bounds = parse_fan_table_0x2f(&bytes);
                            map.insert(
                                "decoded_bounds".into(),
                                json!({
                                    "from_bios": bounds.from_bios,
                                    "min_rpm": bounds.min_rpm,
                                    "max_rpm": bounds.max_rpm,
                                }),
                            );
                        }
                        OPCODE_GET_SYSTEM_DESIGN_DATA => {
                            let sd = parse_system_design_0x28(&bytes);
                            map.insert(
                                "decoded".into(),
                                json!({
                                    "thermal_policy_version": sd.thermal_policy_version,
                                    "software_fan_control": sd.software_fan_control,
                                }),
                            );
                        }
                        OPCODE_GET_TEMP => {
                            let temp = bytes
                                .first()
                                .copied()
                                .filter(|&t| (1..=120).contains(&t));
                            map.insert("decoded_temp_c".into(), json!(temp));
                        }
                        _ => {}
                    }
                }
            }
        }
        reads.insert(label.into(), entry);
    }

    // Extended read-only capability queries when elevated (never sends any write opcode).
    let capabilities = if elevated {
        let mut caps = serde_json::Map::new();
        for (label, cmd, op) in [
            ("0x10_get_fan_count", HP_CMD_GROUP_THERMAL, OPCODE_GET_FAN_COUNT),
            ("0x21_get_gpu_power", HP_CMD_GROUP_THERMAL, OPCODE_GET_GPU_POWER),
            ("0x52_get_gpu_mode_cmd1", HP_CMD_READ, OPCODE_GPU_MODE),
            ("0x52_get_gpu_mode_gm", HP_CMD_GROUP_THERMAL, OPCODE_GPU_MODE),
            ("0x20009_0x01_kbd_type", HP_CMD_GROUP_KEYBOARD, OPCODE_KBD_GET_TYPE),
            (
                "0x20009_0x02_kbd_color_table",
                HP_CMD_GROUP_KEYBOARD,
                OPCODE_KBD_GET_COLOR_TABLE,
            ),
            (
                "0x20009_0x04_kbd_backlight",
                HP_CMD_GROUP_KEYBOARD,
                OPCODE_KBD_GET_BACKLIGHT,
            ),
        ] {
            caps.insert(label.into(), probe_bios_entry(svc, cmd, op));
        }
        json!(caps)
    } else {
        json!({
            "skipped": true,
            "reason": "Run elevated (Administrator) to collect hpqBIntM raw capability replies"
        })
    };

    json!({
        "elevated": elevated,
        "namespace_connected": true,
        "classes": classes,
        "readonly_queries": reads,
        "capability_queries": capabilities,
        "driverless_temp_fallback": {
            "msacpi_thermal_zones_c": acpi_temps,
            "perf_thermal_zones_c": perf_temps,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_zero_and_out_of_range_0x2e_payloads() {
        assert!(validate_0x2e_payload(&[0, 0, 0, 0]).is_err());
        assert!(validate_0x2e_payload(&[0, 30, 0, 0]).is_err());
        assert!(validate_0x2e_payload(&[30, 0, 0, 0]).is_err());
        assert!(validate_0x2e_payload(&[19, 30, 0, 0]).is_err());
        assert!(validate_0x2e_payload(&[30, 62, 0, 0]).is_err());
        assert!(validate_0x2e_payload(&[20]).is_err());
        assert!(validate_0x2e_payload(&[20, 61, 0, 0]).is_ok());
        assert!(validate_0x2e_payload(&[35, 42, 0, 0]).is_ok());
    }

    #[test]
    fn parses_0x2f_fan_table_and_clamps_to_safe_bounds() {
        // Layout A: 2 fans, 3 entries: (1800, 1900), (3500, 3800), (5400, 5600)
        let data = vec![2, 3, 18, 19, 0, 35, 38, 1, 54, 56, 2];
        let bounds = parse_fan_table_0x2f(&data);
        assert!(bounds.from_bios);
        // Min clamped up to MIN_MANUAL_RPM (2000), max tightened to BIOS 5400/5600.
        assert_eq!(bounds.min_rpm, [2000, 2000]);
        assert_eq!(bounds.max_rpm, [5400, 5600]);
        assert_eq!(bounds.clamp_rpm([1500, 6100]), [2000, 5600]);

        // Unrecognized/empty table falls back safely to defaults.
        let empty = parse_fan_table_0x2f(&[0; 16]);
        assert!(!empty.from_bios);
        assert_eq!(empty.min_rpm, [MIN_MANUAL_RPM; 2]);
        assert_eq!(empty.max_rpm, [MAX_MANUAL_RPM; 2]);
    }

    #[test]
    fn parses_real_8bd4_f32_42_entry_0x2f_table() {
        // Real 128-byte 0x2F capture from HP Victus 16-s0xxx (Board 8BD4, BIOS F.32):
        // header = [fan_count=2, entry_count=0x2A (42)], followed by 42 x 3-byte triplets.
        const CAPTURE_8BD4_F32: [u8; 128] = [
            0x02, 0x2A, 0x00, 0x00, 0x0F, 0x12, 0x15, 0x19, 0x13, 0x16, 0x1A, 0x14, 0x17, 0x1A,
            0x15, 0x18, 0x1B, 0x16, 0x19, 0x1C, 0x17, 0x1A, 0x1E, 0x18, 0x1B, 0x1F, 0x19, 0x1C,
            0x20, 0x1A, 0x1D, 0x21, 0x1B, 0x1E, 0x22, 0x1C, 0x1F, 0x23, 0x1D, 0x20, 0x24, 0x1E,
            0x21, 0x24, 0x1F, 0x22, 0x25, 0x20, 0x23, 0x26, 0x21, 0x24, 0x27, 0x22, 0x25, 0x28,
            0x23, 0x26, 0x29, 0x24, 0x27, 0x29, 0x25, 0x28, 0x29, 0x26, 0x29, 0x29, 0x27, 0x2A,
            0x2A, 0x28, 0x2B, 0x2B, 0x29, 0x2C, 0x2D, 0x2A, 0x2D, 0x2E, 0x2B, 0x2E, 0x2E, 0x2C,
            0x2F, 0x2F, 0x2D, 0x30, 0x2F, 0x2E, 0x31, 0x30, 0x2F, 0x32, 0x31, 0x30, 0x33, 0x31,
            0x31, 0x34, 0x31, 0x32, 0x35, 0x32, 0x33, 0x36, 0x33, 0x34, 0x37, 0x33, 0x35, 0x38,
            0x33, 0x36, 0x39, 0x33, 0x37, 0x3A, 0x33, 0x38, 0x3B, 0x33, 0x39, 0x3C, 0x33, 0x3A,
            0x3D, 0x34,
        ];
        let bounds = parse_fan_table_0x2f(&CAPTURE_8BD4_F32);
        assert!(bounds.from_bios);
        assert_eq!(bounds.min_rpm, [2000, 2100]);
        assert_eq!(bounds.max_rpm, [5800, 6100]);
    }

    #[test]
    fn gpu_power_encode_decode_preserves_safe_peak_temp() {
        let encoded = encode_gpu_power_0x22(GpuPower::Boost, 0);
        assert_eq!(encoded, [1, 1, 1, DEFAULT_GPU_PEAK_TEMP_C]);
        assert_eq!(
            parse_gpu_power_0x21(&encoded),
            Some((GpuPower::Boost, DEFAULT_GPU_PEAK_TEMP_C))
        );
        let extra = encode_gpu_power_0x22(GpuPower::Extra, 85);
        assert_eq!(extra, [1, 0, 1, 85]);
        assert_eq!(parse_gpu_power_0x21(&extra), Some((GpuPower::Extra, 85)));
    }

    #[test]
    fn keyboard_color_table_patch_preserves_header_bytes() {
        let mut orig = vec![0u8; 128];
        orig[0] = 0xAA;
        orig[24] = 0xBB;
        orig[37] = 0xCC;
        let zones = [[0xFF, 0xDD, 0x00], [1, 2, 3], [4, 5, 6], [7, 8, 9]];
        let patched = patch_keyboard_color_table(&orig, zones);
        assert_eq!(patched[0], 0xAA);
        assert_eq!(patched[24], 0xBB);
        assert_eq!(patched[37], 0xCC);
        assert_eq!(parse_keyboard_color_table(&patched), Some(zones));
    }
}
