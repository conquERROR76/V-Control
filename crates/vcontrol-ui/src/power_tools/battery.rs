//! Real battery & AC adapter telemetry, AC battery drain detector, and HP Adaptive Battery Optimizer check.
//!
//! - Uses native Win32 Battery IOCTLs (`IOCTL_BATTERY_QUERY_*`) via SetupAPI (no driver, no elevation).
//! - Falls back to `GetSystemPowerStatus` when IOCTL info is unavailable.
//! - Queries HP Adaptive Battery Optimizer strictly read-only via WMI `root\HP\InstrumentedBIOS`
//!   only when the user opens the report (cached afterwards, never polled in `tick()`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::i18n::Lang;
use crate::win_util::PowerSource;

use super::l10n;

/// Discharge rate threshold (in mW, negative = discharging) considered real battery drain on AC.
const AC_DRAIN_RATE_MW: i32 = -1_500;
/// Minimum percentage drop while continuously on AC to trigger a drain warning even if rate is unknown.
const AC_DRAIN_PCT_DROP: u8 = 2;
/// Minimum mWh drop while continuously on AC to trigger a drain warning.
const AC_DRAIN_MWH_DROP: u32 = 500;
/// Consecutive discharging ticks on AC before raising the warning (avoids transient plug-in spikes).
const AC_DRAIN_CONSECUTIVE_TICKS: u32 = 2;
/// Minimum interval between async popup alerts for AC drain.
const AC_DRAIN_POPUP_COOLDOWN: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HpAboStatus {
    Unsupported,
    Enabled(String),
    Disabled(String),
    Other(String),
}

#[derive(Debug, Clone, Default)]
pub struct BatterySnapshot {
    pub present: bool,
    pub ac_online: Option<bool>,
    pub percent: Option<u8>,
    pub designed_mwh: Option<u32>,
    pub full_charged_mwh: Option<u32>,
    pub remaining_mwh: Option<u32>,
    pub cycle_count: Option<u32>,
    /// Positive = charging (W), negative = discharging (W), 0.0 = idle.
    pub rate_w: Option<f64>,
    pub rate_mw: Option<i32>,
    pub voltage_mv: Option<u32>,
    pub charging: bool,
    pub discharging: bool,
    pub relative_capacity: bool,
    pub chemistry: Option<String>,
    pub device_name: Option<String>,
}

impl BatterySnapshot {
    pub fn health_pct(&self) -> Option<f64> {
        if self.relative_capacity {
            return None;
        }
        let design = self.designed_mwh.filter(|&d| d > 0)?;
        let full = self.full_charged_mwh.filter(|&f| f > 0)?;
        Some((full as f64 / design as f64) * 100.0)
    }

    pub fn demo(power_source: PowerSource) -> Self {
        let on_ac = !matches!(power_source, PowerSource::Battery(_));
        Self {
            present: true,
            ac_online: Some(on_ac),
            percent: Some(if on_ac { 84 } else { 76 }),
            designed_mwh: Some(70_070),
            full_charged_mwh: Some(62_640),
            remaining_mwh: Some(if on_ac { 52_618 } else { 47_606 }),
            cycle_count: Some(142),
            rate_w: Some(if on_ac { 12.4 } else { -18.5 }),
            rate_mw: Some(if on_ac { 12_400 } else { -18_500 }),
            voltage_mv: Some(15_840),
            charging: on_ac,
            discharging: !on_ac,
            relative_capacity: false,
            chemistry: Some("LION".to_string()),
            device_name: Some("HP WK04070XL (Demo)".to_string()),
        }
    }
}

#[derive(Default)]
pub struct BatteryTracker {
    pub last: BatterySnapshot,
    pub ac_drain_warning: bool,
    ac_anchor_pct: Option<u8>,
    ac_anchor_mwh: Option<u32>,
    ac_drain_streak: u32,
    last_popup: Option<Instant>,
    hp_abo_cache: Option<HpAboStatus>,
}

impl BatteryTracker {
    /// Updates battery telemetry and AC-drain detection from a live reading (or demo simulation).
    /// Returns `true` if a brand-new AC battery drain popup should be displayed.
    pub fn tick(&mut self, demo_mode: bool, power_source: PowerSource, lang: Lang) -> bool {
        let snap = if demo_mode {
            BatterySnapshot::demo(power_source)
        } else {
            query_battery_snapshot()
        };
        let should_alert = self.ingest(snap, Instant::now());
        if should_alert && !demo_mode {
            spawn_ac_drain_alert(lang);
        }
        should_alert
    }

    /// Pure state update for deterministic testing. Returns `true` when an alert popup is due.
    pub fn ingest(&mut self, snap: BatterySnapshot, now: Instant) -> bool {
        let was_warning = self.ac_drain_warning;
        let on_ac = snap.ac_online == Some(true) && snap.present;

        if !on_ac {
            self.ac_anchor_pct = None;
            self.ac_anchor_mwh = None;
            self.ac_drain_streak = 0;
            self.ac_drain_warning = false;
            self.last = snap;
            return false;
        }

        // Track peak charge while continuously on AC so any sustained drop is detected.
        if let Some(pct) = snap.percent {
            self.ac_anchor_pct = Some(self.ac_anchor_pct.map_or(pct, |a| a.max(pct)));
        }
        if let Some(mwh) = snap
            .remaining_mwh
            .filter(|&v| v > 0 && !snap.relative_capacity)
        {
            self.ac_anchor_mwh = Some(self.ac_anchor_mwh.map_or(mwh, |a| a.max(mwh)));
        }

        let actively_discharging =
            snap.discharging || snap.rate_mw.is_some_and(|r| r <= AC_DRAIN_RATE_MW);
        let actively_charging = snap.charging || snap.rate_mw.is_some_and(|r| r >= 500);

        let pct_dropped = match (self.ac_anchor_pct, snap.percent) {
            (Some(anchor), Some(cur)) => anchor.saturating_sub(cur) >= AC_DRAIN_PCT_DROP,
            _ => false,
        };
        let mwh_dropped = match (self.ac_anchor_mwh, snap.remaining_mwh) {
            (Some(anchor), Some(cur)) if !snap.relative_capacity => {
                anchor.saturating_sub(cur) >= AC_DRAIN_MWH_DROP
            }
            _ => false,
        };

        if actively_discharging {
            self.ac_drain_streak = self.ac_drain_streak.saturating_add(1);
        } else if actively_charging {
            self.ac_drain_streak = 0;
            self.ac_drain_warning = false;
        }

        if self.ac_drain_streak >= AC_DRAIN_CONSECUTIVE_TICKS || pct_dropped || mwh_dropped {
            self.ac_drain_warning = true;
        }

        self.last = snap;

        if self.ac_drain_warning && !was_warning {
            let cooled_down = self
                .last_popup
                .is_none_or(|t| now.saturating_duration_since(t) >= AC_DRAIN_POPUP_COOLDOWN);
            if cooled_down {
                self.last_popup = Some(now);
                return true;
            }
        }
        false
    }

    pub fn show_report(&mut self, demo_mode: bool, power_source: PowerSource, lang: Lang) {
        let snap = if demo_mode {
            BatterySnapshot::demo(power_source)
        } else {
            let s = query_battery_snapshot();
            self.ingest(s.clone(), Instant::now());
            s
        };

        let abo = if demo_mode {
            HpAboStatus::Enabled("Adaptive Battery Optimizer: Enabled (Demo)".into())
        } else {
            if self.hp_abo_cache.is_none() {
                self.hp_abo_cache = Some(query_hp_adaptive_battery_optimizer());
            }
            self.hp_abo_cache
                .clone()
                .unwrap_or(HpAboStatus::Unsupported)
        };

        let body = format_report(&snap, &abo, self.ac_drain_warning, demo_mode, lang);
        let title = l10n::battery_report_title(lang).to_string();
        spawn_info_popup(title, body, self.ac_drain_warning);
    }
}

pub fn format_report(
    snap: &BatterySnapshot,
    abo: &HpAboStatus,
    ac_drain_warning: bool,
    demo_mode: bool,
    lang: Lang,
) -> String {
    let mut out = String::new();
    if demo_mode {
        out.push_str(l10n::demo_note(lang));
        out.push_str("\n\n");
    }

    if !snap.present {
        out.push_str(l10n::battery_none(lang));
        return out;
    }

    let power_val = match snap.ac_online {
        Some(true) => l10n::val_ac(lang),
        Some(false) => l10n::val_battery(lang),
        None => l10n::val_unknown(lang),
    };
    out.push_str(&format!("{}: {power_val}\n", l10n::lbl_power_source(lang)));

    let pct_str = snap
        .percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "—".into());
    out.push_str(&format!("{}: {pct_str}\n", l10n::lbl_charge_level(lang)));

    let health_str = snap
        .health_pct()
        .map(|h| format!("{h:.1}%"))
        .unwrap_or_else(|| "—".into());
    out.push_str(&format!("{}: {health_str}\n", l10n::lbl_health(lang)));

    let cycle_str = snap
        .cycle_count
        .map(|c| c.to_string())
        .unwrap_or_else(|| "—".into());
    out.push_str(&format!("{}: {cycle_str}\n", l10n::lbl_cycles(lang)));

    let cap_str = if snap.relative_capacity {
        "—".into()
    } else {
        match (snap.full_charged_mwh, snap.designed_mwh) {
            (Some(full), Some(design)) if design > 0 => {
                format!(
                    "{:.2} Wh / {:.2} Wh ({full} / {design} mWh)",
                    full as f64 / 1000.0,
                    design as f64 / 1000.0
                )
            }
            (Some(full), _) => format!("{:.2} Wh ({full} mWh)", full as f64 / 1000.0),
            _ => "—".into(),
        }
    };
    out.push_str(&format!("{}: {cap_str}\n", l10n::lbl_capacity(lang)));

    if let Some(rem) = snap
        .remaining_mwh
        .filter(|&v| v > 0 && !snap.relative_capacity)
    {
        out.push_str(&format!(
            "{}: {:.2} Wh ({rem} mWh)\n",
            l10n::lbl_remaining(lang),
            rem as f64 / 1000.0
        ));
    }

    let rate_state = if snap.charging {
        l10n::state_charging(lang)
    } else if snap.discharging {
        l10n::state_discharging(lang)
    } else {
        l10n::state_idle(lang)
    };
    let rate_str = match snap.rate_w {
        Some(w) if w.abs() >= 0.05 => format!("{w:+.1} W ({rate_state})"),
        Some(_) => format!("0.0 W ({rate_state})"),
        None => rate_state.to_string(),
    };
    out.push_str(&format!("{}: {rate_str}\n", l10n::lbl_power_rate(lang)));

    if let Some(mv) = snap.voltage_mv.filter(|&v| v > 0) {
        out.push_str(&format!(
            "{}: {:.2} V ({mv} mV)\n",
            l10n::lbl_voltage(lang),
            mv as f64 / 1000.0
        ));
    }

    if snap.chemistry.is_some() || snap.device_name.is_some() {
        let chem = snap.chemistry.as_deref().unwrap_or("—");
        let name = snap.device_name.as_deref().unwrap_or("—");
        out.push_str(&format!("{}: {chem} / {name}\n", l10n::lbl_chemistry(lang)));
    }

    out.push('\n');
    let abo_text = match abo {
        HpAboStatus::Unsupported => l10n::abo_unsupported(lang).to_string(),
        HpAboStatus::Enabled(detail) => format!("{} — {detail}", l10n::abo_enabled(lang)),
        HpAboStatus::Disabled(detail) => format!("{} — {detail}", l10n::abo_disabled(lang)),
        HpAboStatus::Other(detail) => detail.clone(),
    };
    out.push_str(&format!("{}: {abo_text}\n", l10n::lbl_hp_abo(lang)));

    out.push('\n');
    if ac_drain_warning {
        out.push_str(l10n::ac_drain_status_warn(lang));
    } else {
        out.push_str(l10n::ac_drain_status_ok(lang));
    }

    out
}

static REPORT_POPUP_OPEN: AtomicBool = AtomicBool::new(false);
static DRAIN_POPUP_OPEN: AtomicBool = AtomicBool::new(false);

fn spawn_info_popup(title: String, body: String, warn: bool) {
    if REPORT_POPUP_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("vcontrol-battery-report".into())
        .spawn(move || {
            show_message_box(&title, &body, warn);
            REPORT_POPUP_OPEN.store(false, Ordering::Release);
        });
}

fn spawn_ac_drain_alert(lang: Lang) {
    if DRAIN_POPUP_OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    let title = l10n::ac_drain_title(lang).to_string();
    let body = l10n::ac_drain_body(lang).to_string();
    let _ = std::thread::Builder::new()
        .name("vcontrol-ac-drain-alert".into())
        .spawn(move || {
            show_message_box(&title, &body, true);
            DRAIN_POPUP_OPEN.store(false, Ordering::Release);
        });
}

#[cfg(windows)]
fn show_message_box(title: &str, body: &str, warn: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    };

    let t = crate::win_util::to_wide_null(title);
    let b = crate::win_util::to_wide_null(body);
    let flags = MB_OK
        | MB_SETFOREGROUND
        | if warn {
            MB_ICONWARNING
        } else {
            MB_ICONINFORMATION
        };
    unsafe {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            flags,
        );
    }
}

#[cfg(not(windows))]
fn show_message_box(_title: &str, _body: &str, _warn: bool) {}

#[cfg(windows)]
pub fn query_battery_snapshot() -> BatterySnapshot {
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    };
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Power::{
        BatteryDeviceName, BatteryInformation, GetSystemPowerStatus, BATTERY_CAPACITY_RELATIVE,
        BATTERY_CHARGING, BATTERY_DISCHARGING, BATTERY_INFORMATION, BATTERY_POWER_ON_LINE,
        BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_UNKNOWN_CAPACITY, BATTERY_UNKNOWN_RATE,
        BATTERY_UNKNOWN_VOLTAGE, BATTERY_WAIT_STATUS, IOCTL_BATTERY_QUERY_INFORMATION,
        IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG, SYSTEM_POWER_STATUS,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    const GUID_DEVICE_BATTERY: GUID =
        GUID::from_u128(0x7263_1e54_78a4_11d0_bcf7_00aa_00b7_b32a);

    let mut snap = BatterySnapshot::default();

    // Baseline from GetSystemPowerStatus
    unsafe {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut sps).is_ok() {
            snap.ac_online = match sps.ACLineStatus {
                1 => Some(true),
                0 => Some(false),
                _ => None,
            };
            if sps.BatteryLifePercent <= 100 {
                snap.percent = Some(sps.BatteryLifePercent);
            }
            if (sps.BatteryFlag & 128) == 0 && sps.BatteryFlag != 255 {
                snap.present = true;
            }
            if (sps.BatteryFlag & 8) != 0 {
                snap.charging = true;
            }
        }
    }

    // Detailed telemetry via Battery Device IOCTL
    unsafe {
        let Ok(hdev) = SetupDiGetClassDevsW(
            Some(&GUID_DEVICE_BATTERY),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) else {
            return snap;
        };

        let mut dev_idx = 0u32;
        loop {
            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiEnumDeviceInterfaces(
                hdev,
                None,
                &GUID_DEVICE_BATTERY,
                dev_idx,
                &mut iface_data,
            )
            .is_err()
            {
                break;
            }
            dev_idx += 1;

            let mut req_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface_data,
                None,
                0,
                Some(&mut req_size),
                None,
            );
            if req_size < std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 {
                continue;
            }

            let mut buf = vec![0u8; req_size as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface_data,
                Some(detail),
                req_size,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }

            let path_ptr = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let Ok(handle) = CreateFileW(
                PCWSTR(path_ptr),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            ) else {
                continue;
            };
            if handle == INVALID_HANDLE_VALUE {
                continue;
            }

            let wait_timeout: u32 = 0;
            let mut tag: u32 = 0;
            let mut returned: u32 = 0;
            let tag_ok = DeviceIoControl(
                handle,
                IOCTL_BATTERY_QUERY_TAG,
                Some((&wait_timeout as *const u32).cast()),
                std::mem::size_of::<u32>() as u32,
                Some((&mut tag as *mut u32).cast()),
                std::mem::size_of::<u32>() as u32,
                Some(&mut returned),
                None,
            )
            .is_ok()
                && tag != 0;

            if tag_ok {
                snap.present = true;

                let bqi = BATTERY_QUERY_INFORMATION {
                    BatteryTag: tag,
                    InformationLevel: BatteryInformation,
                    AtRate: 0,
                };
                let mut bi = BATTERY_INFORMATION::default();
                if DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    Some((&bqi as *const BATTERY_QUERY_INFORMATION).cast()),
                    std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    Some((&mut bi as *mut BATTERY_INFORMATION).cast()),
                    std::mem::size_of::<BATTERY_INFORMATION>() as u32,
                    Some(&mut returned),
                    None,
                )
                .is_ok()
                {
                    snap.relative_capacity = (bi.Capabilities & BATTERY_CAPACITY_RELATIVE) != 0;
                    if bi.DesignedCapacity > 0 && bi.DesignedCapacity != BATTERY_UNKNOWN_CAPACITY {
                        snap.designed_mwh = Some(bi.DesignedCapacity);
                    }
                    if bi.FullChargedCapacity > 0
                        && bi.FullChargedCapacity != BATTERY_UNKNOWN_CAPACITY
                    {
                        snap.full_charged_mwh = Some(bi.FullChargedCapacity);
                    }
                    if bi.CycleCount > 0 {
                        snap.cycle_count = Some(bi.CycleCount);
                    }
                    let chem: String = bi
                        .Chemistry
                        .iter()
                        .copied()
                        .take_while(|&b| b != 0)
                        .filter(|b| b.is_ascii_graphic())
                        .map(char::from)
                        .collect();
                    if !chem.is_empty() {
                        snap.chemistry = Some(chem);
                    }
                }

                // Device name
                let bqi_name = BATTERY_QUERY_INFORMATION {
                    BatteryTag: tag,
                    InformationLevel: BatteryDeviceName,
                    AtRate: 0,
                };
                let mut name_buf = [0u16; 128];
                if DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_INFORMATION,
                    Some((&bqi_name as *const BATTERY_QUERY_INFORMATION).cast()),
                    std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                    Some(name_buf.as_mut_ptr().cast()),
                    std::mem::size_of_val(&name_buf) as u32,
                    Some(&mut returned),
                    None,
                )
                .is_ok()
                {
                    let len = name_buf
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(name_buf.len());
                    let s = String::from_utf16_lossy(&name_buf[..len])
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        snap.device_name = Some(s);
                    }
                }

                // Live status (capacity, voltage, charge/discharge rate)
                let bws = BATTERY_WAIT_STATUS {
                    BatteryTag: tag,
                    Timeout: 0,
                    PowerState: 0,
                    LowCapacity: 0,
                    HighCapacity: 0,
                };
                let mut bs = BATTERY_STATUS::default();
                if DeviceIoControl(
                    handle,
                    IOCTL_BATTERY_QUERY_STATUS,
                    Some((&bws as *const BATTERY_WAIT_STATUS).cast()),
                    std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
                    Some((&mut bs as *mut BATTERY_STATUS).cast()),
                    std::mem::size_of::<BATTERY_STATUS>() as u32,
                    Some(&mut returned),
                    None,
                )
                .is_ok()
                {
                    snap.ac_online = Some((bs.PowerState & BATTERY_POWER_ON_LINE) != 0);
                    snap.charging = (bs.PowerState & BATTERY_CHARGING) != 0;
                    snap.discharging = (bs.PowerState & BATTERY_DISCHARGING) != 0;
                    if bs.Capacity != BATTERY_UNKNOWN_CAPACITY {
                        snap.remaining_mwh = Some(bs.Capacity);
                    }
                    if bs.Voltage != BATTERY_UNKNOWN_VOLTAGE && bs.Voltage > 0 {
                        snap.voltage_mv = Some(bs.Voltage);
                    }
                    if bs.Rate != BATTERY_UNKNOWN_RATE as i32 {
                        let signed_mw = if snap.discharging && bs.Rate > 0 {
                            -bs.Rate
                        } else {
                            bs.Rate
                        };
                        snap.rate_mw = Some(signed_mw);
                        snap.rate_w = Some(signed_mw as f64 / 1000.0);
                    }
                }

                let _ = CloseHandle(handle);
                break;
            }

            let _ = CloseHandle(handle);
        }

        let _ = SetupDiDestroyDeviceInfoList(hdev);
    }

    snap
}

#[cfg(not(windows))]
pub fn query_battery_snapshot() -> BatterySnapshot {
    BatterySnapshot::default()
}

/// Strictly read-only query of HP BIOS WMI (`root\HP\InstrumentedBIOS:HP_BIOSSetting`)
/// for Adaptive Battery Optimizer / Battery Care Function.
#[cfg(windows)]
pub fn query_hp_adaptive_battery_optimizer() -> HpAboStatus {
    use windows::core::BSTR;
    use windows::Win32::Foundation::RPC_E_TOO_LATE;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoSetProxyBlanket, CoUninitialize,
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY,
    };

    // Run on a short-lived worker thread so COM apartment model never conflicts with UI STA.
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("vcontrol-hp-abo".into())
        .spawn(move || {
            let status = unsafe {
                let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
                let com_init = hr.is_ok();
                let res = (|| -> Option<HpAboStatus> {
                    let sec = CoInitializeSecurity(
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
                    if let Err(err) = sec {
                        if err.code() != RPC_E_TOO_LATE {
                            return None;
                        }
                    }

                    let locator: IWbemLocator =
                        CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
                    let svc = locator
                        .ConnectServer(
                            &BSTR::from(r"root\HP\InstrumentedBIOS"),
                            &BSTR::new(),
                            &BSTR::new(),
                            &BSTR::new(),
                            0,
                            &BSTR::new(),
                            None,
                        )
                        .ok()?;

                    let _ = CoSetProxyBlanket(
                        &svc,
                        RPC_C_AUTHN_WINNT,
                        RPC_C_AUTHZ_NONE,
                        None,
                        RPC_C_AUTHN_LEVEL_CALL,
                        RPC_C_IMP_LEVEL_IMPERSONATE,
                        None,
                        EOAC_NONE,
                    );

                    let enumerator = svc
                        .ExecQuery(
                            &BSTR::from("WQL"),
                            &BSTR::from(
                                "SELECT Name, Value, CurrentValue FROM HP_BIOSSetting WHERE Name LIKE '%Battery%'",
                            ),
                            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                            None,
                        )
                        .ok()?;

                    let mut found: Option<HpAboStatus> = None;
                    loop {
                        let mut objs: [Option<IWbemClassObject>; 1] = [None];
                        let mut returned = 0u32;
                        let hr = enumerator.Next(2_000, &mut objs, &mut returned);
                        if hr.is_err() || returned == 0 {
                            break;
                        }
                        let Some(obj) = objs[0].take() else {
                            break;
                        };
                        let name = wmi_get_string(&obj, "Name").unwrap_or_default();
                        let lower = name.to_ascii_lowercase();
                        if !lower.contains("adaptive battery") && !lower.contains("battery care") {
                            continue;
                        }
                        let val = wmi_get_string(&obj, "CurrentValue")
                            .or_else(|| wmi_get_string(&obj, "Value"))
                            .unwrap_or_default();
                        let parsed = parse_hp_abo_value(&name, &val);
                        // Prefer exact "Adaptive Battery Optimizer" if multiple match
                        if lower.contains("adaptive battery") {
                            return Some(parsed);
                        }
                        found = Some(parsed);
                    }
                    found
                })();
                if com_init {
                    CoUninitialize();
                }
                res.unwrap_or(HpAboStatus::Unsupported)
            };
            let _ = tx.send(status);
        });

    rx.recv_timeout(Duration::from_millis(2_500))
        .unwrap_or(HpAboStatus::Unsupported)
}

#[cfg(windows)]
unsafe fn wmi_get_string(
    obj: &windows::Win32::System::Wmi::IWbemClassObject,
    field: &str,
) -> Option<String> {
    use windows::core::{PCWSTR, VARIANT};
    let mut var = VARIANT::default();
    let wide = crate::win_util::to_wide_null(field);
    obj.Get(PCWSTR(wide.as_ptr()), 0, &mut var, None, None)
        .ok()?;
    let s = var.to_string();
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(not(windows))]
pub fn query_hp_adaptive_battery_optimizer() -> HpAboStatus {
    HpAboStatus::Unsupported
}

pub fn parse_hp_abo_value(name: &str, raw_val: &str) -> HpAboStatus {
    // HP_BIOSSetting Value often looks like "*Enable,Disable" or "Enable,*Disable" or "Enabled"
    let active = raw_val
        .split(',')
        .find(|part| part.trim().starts_with('*'))
        .map(|part| part.trim().trim_start_matches('*').trim())
        .unwrap_or_else(|| raw_val.trim());

    let detail = if active.is_empty() {
        name.to_string()
    } else {
        format!("{name}: {active}")
    };

    let lower = active.to_ascii_lowercase();
    if lower.starts_with("enable") || lower.contains("activated") || lower == "on" {
        HpAboStatus::Enabled(detail)
    } else if lower.starts_with("disable") || lower == "off" {
        HpAboStatus::Disabled(detail)
    } else {
        HpAboStatus::Other(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ac_snap(pct: u8, mwh: u32, rate_mw: i32, discharging: bool) -> BatterySnapshot {
        BatterySnapshot {
            present: true,
            ac_online: Some(true),
            percent: Some(pct),
            designed_mwh: Some(70_000),
            full_charged_mwh: Some(63_000),
            remaining_mwh: Some(mwh),
            cycle_count: Some(88),
            rate_w: Some(rate_mw as f64 / 1000.0),
            rate_mw: Some(rate_mw),
            voltage_mv: Some(15_600),
            charging: rate_mw > 500 && !discharging,
            discharging,
            relative_capacity: false,
            chemistry: Some("LION".into()),
            device_name: Some("TestBat".into()),
        }
    }

    #[test]
    fn health_pct_calculation_and_relative_guard() {
        let s = ac_snap(80, 50_000, 0, false);
        assert!((s.health_pct().unwrap() - 90.0).abs() < 0.01);

        let mut rel = s.clone();
        rel.relative_capacity = true;
        assert!(rel.health_pct().is_none());
    }

    #[test]
    fn ac_drain_warning_requires_sustained_discharge_or_drop() {
        let mut tracker = BatteryTracker::default();
        let t0 = Instant::now();

        // Single transient discharge tick does NOT immediately fire
        assert!(!tracker.ingest(ac_snap(90, 56_000, -4_000, true), t0));
        assert!(!tracker.ac_drain_warning);

        // Second consecutive discharging tick on AC fires warning
        assert!(tracker.ingest(
            ac_snap(90, 55_900, -4_200, true),
            t0 + Duration::from_secs(3)
        ));
        assert!(tracker.ac_drain_warning);

        // Sustained warning does not re-trigger popup on every tick
        assert!(!tracker.ingest(
            ac_snap(89, 55_700, -4_500, true),
            t0 + Duration::from_secs(6)
        ));

        // Charging clears the warning
        assert!(!tracker.ingest(
            ac_snap(90, 56_000, 15_000, false),
            t0 + Duration::from_secs(9)
        ));
        assert!(!tracker.ac_drain_warning);
    }

    #[test]
    fn ac_drain_detects_percentage_drop_even_without_rate() {
        let mut tracker = BatteryTracker::default();
        let t0 = Instant::now();
        let mut s1 = ac_snap(95, 60_000, 0, false);
        s1.rate_mw = None;
        s1.rate_w = None;
        assert!(!tracker.ingest(s1, t0));

        let mut s2 = ac_snap(93, 59_800, 0, false);
        s2.rate_mw = None;
        s2.rate_w = None;
        assert!(tracker.ingest(s2, t0 + Duration::from_secs(30)));
        assert!(tracker.ac_drain_warning);
    }

    #[test]
    fn hp_abo_value_parsing() {
        assert_eq!(
            parse_hp_abo_value("Adaptive Battery Optimizer", "*Enable,Disable"),
            HpAboStatus::Enabled("Adaptive Battery Optimizer: Enable".into())
        );
        assert_eq!(
            parse_hp_abo_value("Adaptive Battery Optimizer", "Enable,*Disable"),
            HpAboStatus::Disabled("Adaptive Battery Optimizer: Disable".into())
        );
        assert_eq!(
            parse_hp_abo_value("Adaptive Battery Optimizer", "Enabled / Activated"),
            HpAboStatus::Enabled("Adaptive Battery Optimizer: Enabled / Activated".into())
        );
    }

    #[test]
    fn report_formats_in_all_five_languages() {
        let snap = BatterySnapshot::demo(PowerSource::Ac);
        let abo = HpAboStatus::Enabled("Adaptive Battery Optimizer: Enable".into());
        for lang in Lang::ALL {
            let txt = format_report(&snap, &abo, true, false, lang);
            assert!(txt.contains("89.4%"));
            assert!(txt.contains("142"));
            assert!(txt.contains("Adaptive Battery Optimizer"));
            assert!(txt.contains(l10n::ac_drain_status_warn(lang)));
        }
    }
}
