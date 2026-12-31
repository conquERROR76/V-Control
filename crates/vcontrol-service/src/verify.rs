//! Elevated interactive hardware verification (`vcontrol-service verify`).
//!
//! Tests each `Feature` on the current `(board_id, bios_version)` one at a time,
//! checks RPM read-back where applicable, ALWAYS restores prior state / BIOS Auto,
//! asks the user to confirm, and saves verified features to the admin-only
//! `%ProgramData%\V-Control\verified.json`.

use std::io::{self, Write};
use std::time::Duration;

use vcontrol_core::board::VerifiedFeaturesFile;
use vcontrol_core::control::{Feature, GpuPower, Keyboard};

use crate::heartbeat::now_unix_ms;
use crate::security::is_elevated;
use crate::store::{FileVerifiedStore, VerifiedStore};
use crate::thermal::{Sleeper, StdSleeper, ThermalHardware};
use crate::wmi::WmiWorker;

const VERIFY_FAN_SETTLE: Duration = Duration::from_secs(3);
const VERIFY_RESTORE_SETTLE: Duration = Duration::from_secs(2);
const VERIFY_KBD_HOLD: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptAnswer {
    Yes,
    No,
    Quit,
}

pub trait VerifyPrompt {
    fn info(&mut self, msg: &str);
    fn ask_yes_no_quit(&mut self, prompt: &str) -> PromptAnswer;
    fn ask_confirm(&mut self, prompt: &str) -> bool;
}

struct ConsolePrompt;

impl VerifyPrompt for ConsolePrompt {
    fn info(&mut self, msg: &str) {
        println!("{msg}");
    }

    fn ask_yes_no_quit(&mut self, prompt: &str) -> PromptAnswer {
        print!("{prompt} [y/N/q]: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            return PromptAnswer::Quit;
        }
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => PromptAnswer::Yes,
            "q" | "quit" => PromptAnswer::Quit,
            _ => PromptAnswer::No,
        }
    }

    fn ask_confirm(&mut self, prompt: &str) -> bool {
        print!("{prompt} [y/N]: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
    }
}

use windows::{
    core::{w, PCWSTR},
    Win32::UI::WindowsAndMessaging::*,
};

use windows::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE},
    System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE},
};
const GATE: PCWSTR = w!("Global\\VControlHardwareVerification");
struct Gate(HANDLE);
impl Drop for Gate {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn in_progress() -> bool {
    unsafe {
        OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, GATE)
            .map(Gate)
            .is_ok()
    }
}
struct Wizard {
    fan: bool,
    details: String,
    lang: usize,
}
impl Wizard {
    fn dialog(&mut self, msg: &str, flags: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        let body: Vec<u16> = format!("{}\n{}", self.details, msg)
            .encode_utf16()
            .chain([0])
            .collect();
        self.details.clear();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                w!("V-Control · Hardware verification"),
                flags | MB_SETFOREGROUND,
            )
        }
    }
}
impl VerifyPrompt for Wizard {
    fn info(&mut self, msg: &str) {
        self.details.push_str(msg);
        self.details.push('\n');
    }
    fn ask_yes_no_quit(&mut self, msg: &str) -> PromptAnswer {
        if self.fan && !msg.contains("'Fan'") {
            return PromptAnswer::No;
        }
        let q = [
            "Bu test donanım ayarlarını geçici olarak değiştirir. Başlatılsın mı?",
            "Temporarily change hardware settings for this test?",
            "Hardware für diesen Test vorübergehend umstellen?",
            "Временно изменить настройки устройства для теста?",
            "هل تريد تغيير إعدادات الجهاز مؤقتًا للاختبار؟",
        ][self.lang];
        match self.dialog(
            &format!("{msg}\n{q}"),
            MB_YESNOCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
        ) {
            IDYES => PromptAnswer::Yes,
            IDNO => PromptAnswer::No,
            _ => PromptAnswer::Quit,
        }
    }
    fn ask_confirm(&mut self, msg: &str) -> bool {
        let q = [
            "Yalnızca testi ve geri dönüşü doğruladıysanız onaylayın.",
            "Confirm only after checking the result and restoration.",
            "Nur bei erfolgreichem Test und Wiederherstellung bestätigen.",
            "Подтвердите только после проверки результата и восстановления.",
            "أكّد فقط بعد التحقق من النتيجة والاستعادة.",
        ][self.lang];
        self.dialog(
            &format!("{msg}\n{q}"),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn wizard(fan: bool, code: &str) -> Result<(), String> {
    let mut ui = Wizard {
        fan,
        details: String::new(),
        lang: ["TR", "EN", "DE", "RU", "AR"]
            .iter()
            .position(|x| *x == code)
            .unwrap_or(1),
    };
    let res = run(&mut ui);
    ui.dialog(
        res.as_ref()
            .map_or_else(|e| e.as_str(), |_| "Verification complete."),
        MB_OK,
    );
    res
}
pub fn run_verify_cli() -> Result<(), String> {
    run(&mut ConsolePrompt)
}
fn run(prompt: &mut impl VerifyPrompt) -> Result<(), String> {
    if !is_elevated() {
        return Err(
            "`vcontrol-service verify` requires Administrator elevation (run from an elevated terminal)"
                .into(),
        );
    }

    let _gate = unsafe {
        let guard = Gate(CreateMutexW(None, false, GATE).map_err(|e| e.to_string())?);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Err("Verification already running".into());
        }
        guard
    };
    let wmi = WmiWorker::spawn();
    let identity = wmi.read_system_identity()?;
    if vcontrol_core::board::find(&identity.board_id).is_none() {
        wmi.shutdown();
        return Err("Unknown board. Run --probe first.".into());
    }
    let store = FileVerifiedStore::default_path();

    let res = run_verify_session(
        &wmi,
        &StdSleeper,
        &store,
        prompt,
        &identity.board_id,
        &identity.bios_version,
        now_unix_ms(),
    );
    wmi.shutdown();

    let record = res?;
    println!(
        "\nSaved {} verified feature(s) for board '{}' BIOS '{}' to {}",
        record.features.len(),
        record.board_id,
        record.bios_version,
        store.path().display()
    );
    Ok(())
}

/// Core interactive verification state machine (injectable for deterministic fake tests).
pub fn run_verify_session<H, S, V, P>(
    hw: &H,
    sleeper: &S,
    store: &V,
    prompt: &mut P,
    board_id: &str,
    bios_version: &str,
    timestamp_ms: u64,
) -> Result<VerifiedFeaturesFile, String>
where
    H: ThermalHardware,
    S: Sleeper,
    V: VerifiedStore,
    P: VerifyPrompt,
{
    if board_id.trim().is_empty() || bios_version.trim().is_empty() {
        return Err("cannot verify: board_id or bios_version could not be read from WMI".into());
    }

    prompt.info(&format!(
        "V-Control Interactive Hardware Verification\n\
         Board: {board_id} | BIOS: {bios_version}\n\
         Each feature is tested one at a time and immediately restored afterwards.\n\
         Re-verification is automatically required after any BIOS update."
    ));

    let bounds = hw.read_fan_table().unwrap_or_default();
    prompt.info(&format!(
        "Fan table bounds (from_bios={}): min={:?} RPM, max={:?} RPM",
        bounds.from_bios, bounds.min_rpm, bounds.max_rpm
    ));

    let mut verified = store
        .load()
        .filter(|r| r.board_id == board_id && r.bios_version == bios_version && r.version == 1)
        .map(|r| r.features)
        .unwrap_or_default();
    let mut changed = false;

    for &feature in Feature::ALL {
        match prompt.ask_yes_no_quit(&format!(
            "\nTest feature '{}' on {board_id} ({bios_version})?",
            feature.as_str()
        )) {
            PromptAnswer::Quit => {
                prompt.info("Verification stopped by user.");
                break;
            }
            PromptAnswer::No => {
                prompt.info(&format!("Skipping {}.", feature.as_str()));
                continue;
            }
            PromptAnswer::Yes => {}
        }

        changed = true;
        verified.retain(|v| *v != feature);
        let passed = match feature {
            Feature::Thermal => verify_thermal(hw, sleeper, prompt),
            Feature::Fan => verify_fan(hw, sleeper, prompt, bounds),
            Feature::GpuPower => verify_gpu_power(hw, prompt),
            Feature::Keyboard => verify_keyboard(hw, sleeper, prompt),
            Feature::Mux => verify_mux(hw, prompt),
        };

        if passed {
            prompt.info(&format!("[PASS] {} verified.", feature.as_str()));
            verified.push(feature);
        } else {
            prompt.info(&format!("[FAIL/SKIP] {} NOT enabled.", feature.as_str()));
        }
    }

    verified.sort();
    verified.dedup();

    let record = VerifiedFeaturesFile {
        version: 1,
        board_id: board_id.to_string(),
        bios_version: bios_version.to_string(),
        verified_unix_ms: timestamp_ms,
        features: verified,
    };
    if changed {
        store.save(&record)?;
    }
    Ok(record)
}

fn safe_restore_auto<H: ThermalHardware, S: Sleeper>(hw: &H, sleeper: &S) -> Result<(), String> {
    vcontrol_core::handback::restore_auto_verified(hw, None, |d| sleeper.sleep(d))
}

fn verify_thermal<H: ThermalHardware, S: Sleeper, P: VerifyPrompt>(
    hw: &H,
    sleeper: &S,
    prompt: &mut P,
) -> bool {
    let baseline = hw.read_fan_rpm().unwrap_or_default();
    prompt.info(&format!("Baseline fan RPM (0x2D): {baseline:?}"));
    prompt.info("Enabling Max Fan (0x27 {1}) briefly...");

    let write_res = hw.set_max_fan(true);
    let max_rpms = if write_res.is_ok() {
        sleeper.sleep(VERIFY_FAN_SETTLE);
        hw.read_fan_rpm().ok()
    } else {
        None
    };

    // ALWAYS restore via 3-step Auto handback regardless of test result.
    let restore_res = safe_restore_auto(hw, sleeper);
    sleeper.sleep(VERIFY_RESTORE_SETTLE);
    let after_rpms = hw.read_fan_rpm().ok();

    if let Err(e) = write_res {
        prompt.info(&format!("Max Fan write failed: {e}"));
        return false;
    }
    if let Err(e) = restore_res {
        prompt.info(&format!("WARNING: Auto restore returned error: {e}"));
        return false;
    }

    prompt.info(&format!(
        "Observed RPM -> during Max: {max_rpms:?}, after 3-step Auto restore: {after_rpms:?}"
    ));

    let stalled_during = max_rpms
        .as_ref()
        .is_none_or(|r| r.len() != 2 || r.contains(&0));
    let stalled_after = after_rpms
        .as_ref()
        .is_none_or(|r| r.len() != 2 || r.contains(&0));
    if stalled_during || stalled_after {
        prompt.info("RPM read-back detected a 0-RPM fan stall; refusing to verify Thermal.");
        return false;
    }

    prompt.ask_confirm("Did fans ramp up under Max Fan and cleanly return to BIOS Auto?")
}

fn verify_fan<H: ThermalHardware, S: Sleeper, P: VerifyPrompt>(
    hw: &H,
    sleeper: &S,
    prompt: &mut P,
    bounds: crate::thermal::FanTableBounds,
) -> bool {
    let Ok(initial) = hw.read_fan_rpm() else {
        prompt.info("Could not read current fan RPM (0x2D).");
        return false;
    };
    if initial.len() != 2 || initial.contains(&0) || !bounds.from_bios {
        prompt.info(&format!(
            "Two active fans and valid BIOS limits are required (initial={initial:?}, from_bios={}).",
            bounds.from_bios
        ));
        return false;
    }
    // Derive two distinct independent RPM targets directly from BIOS bounds so warm/elevated
    // idle speeds (e.g. 3900-4200 RPM) still have clean headroom without exceeding BIOS max.
    let shared_min = bounds.min_rpm[0].max(bounds.min_rpm[1]);
    let shared_max = bounds.max_rpm[0].min(bounds.max_rpm[1]);
    let high = (shared_max.saturating_sub(400)).min(4800);
    let low = high.saturating_sub(1000).max(shared_min.max(2800));
    let targets = [bounds.clamp_rpm([low, high]), bounds.clamp_rpm([high, low])];
    if high < low.saturating_add(700) || targets[0] != [low, high] || targets[1] != [high, low] {
        prompt.info(&format!(
            "Insufficient RPM headroom (initial={initial:?}, bounds={:?}..={:?}). Retry at idle.",
            bounds.min_rpm, bounds.max_rpm
        ));
        return false;
    }
    let mut ok = true;
    let mut last_target = None;
    for rpm in targets {
        match hw.read_cpu_temp_c() {
            Ok(Some(1..=82)) => {}
            other => {
                prompt.info(&format!(
                    "CPU temperature gate blocked manual fan test (reading={other:?}, max allowed 82 C)."
                ));
                ok = false;
                break;
            }
        }
        if let Err(e) = hw.set_fan_rpm(rpm) {
            prompt.info(&format!("0x2E write {rpm:?} failed: {e}"));
            ok = false;
            break;
        }
        last_target = Some(rpm);
        // Poll up to 7s (500ms steps) so fans have time to spin up or coast down cleanly.
        let mut actual = Vec::new();
        let mut matched = false;
        for _ in 0..14 {
            sleeper.sleep(Duration::from_millis(500));
            actual = hw.read_fan_rpm().unwrap_or_default();
            if actual.len() == 2 && actual.contains(&0) {
                break;
            }
            if tracks(rpm, &actual) {
                matched = true;
                break;
            }
        }
        prompt.info(&format!("RPM target {rpm:?} / observed {actual:?}"));
        if !matched {
            ok = false;
            break;
        }
    }
    let restored =
        vcontrol_core::handback::restore_auto_verified(hw, last_target, |d| sleeper.sleep(d));
    sleeper.sleep(VERIFY_RESTORE_SETTLE);
    let after = hw.read_fan_rpm().unwrap_or_default();
    prompt.info(&format!("Auto: {after:?} / {restored:?}"));
    ok && restored.is_ok()
        && after.len() == 2
        && !after.contains(&0)
        && prompt.ask_confirm("Both fans responded independently and returned to Auto?")
}
fn tracks(target: [u32; 2], actual: &[u32]) -> bool {
    actual.len() == 2
        && target
            .iter()
            .zip(actual)
            .all(|(a, b)| a.abs_diff(*b) <= 450)
}
#[test]
fn coupled_fans_do_not_pass() {
    assert!(!tracks([3500, 4500], &[4000, 4000]));
    assert!(!tracks([3500, 4500], &[3500]));
    assert!(tracks([3500, 4500], &[3400, 4400]));
}

fn verify_gpu_power<H: ThermalHardware, P: VerifyPrompt>(hw: &H, prompt: &mut P) -> bool {
    let orig = hw.read_gpu_power().ok().flatten();
    let Some((orig_level, peak)) = orig else {
        return false;
    };
    let test_level = match orig_level {
        GpuPower::Extra => GpuPower::Base,
        _ => GpuPower::Extra,
    };
    prompt.info(&format!(
        "Current GPU power (0x21): {orig:?}. Testing write {test_level:?} (peak {peak} C) via 0x22..."
    ));

    let write_res = hw.set_gpu_power(test_level, peak);
    let readback = hw.read_gpu_power().ok().flatten();

    // ALWAYS restore original level.
    let restore_res = hw.set_gpu_power(orig_level, peak);

    if let Err(e) = write_res {
        prompt.info(&format!("0x22 write failed: {e}"));
        return false;
    }
    if let Err(e) = restore_res {
        prompt.info(&format!("WARNING: restoring GPU power failed: {e}"));
        return false;
    }

    prompt.info(&format!(
        "GPU power read-back after test write: {readback:?} (restored to {orig_level:?})."
    ));
    if readback.map(|p| p.0) != Some(test_level) {
        return false;
    }
    prompt.ask_confirm("Confirm GPU power control (0x22) succeeded and should be enabled?")
}

fn verify_keyboard<H: ThermalHardware, S: Sleeper, P: VerifyPrompt>(
    hw: &H,
    sleeper: &S,
    prompt: &mut P,
) -> bool {
    let orig = hw.read_keyboard().ok().flatten();
    if orig.is_none() {
        return false;
    }
    let test_kb = Keyboard {
        on: true,
        zones: [[0xFF, 0xDD, 0x00]; 4],
    };
    prompt.info(&format!(
        "Current keyboard state (0x20009): {orig:?}. Setting bykyo yellow (#FFDD00) briefly..."
    ));

    let write_res = hw.set_keyboard(test_kb);
    if write_res.is_ok() {
        sleeper.sleep(VERIFY_KBD_HOLD);
    }

    // ALWAYS restore previous keyboard state if readable.
    let restore_res = match orig {
        Some(prev) => hw.set_keyboard(prev),
        None => Ok(()),
    };

    if let Err(e) = write_res {
        prompt.info(&format!("Keyboard write failed: {e}"));
        return false;
    }
    if let Err(e) = restore_res {
        prompt.info(&format!("WARNING: restoring keyboard state failed: {e}"));
        return false;
    }

    prompt.ask_confirm("Did the keyboard backlight change to yellow and restore cleanly?")
}

fn verify_mux<H: ThermalHardware, P: VerifyPrompt>(hw: &H, prompt: &mut P) -> bool {
    let orig = match hw.read_mux_mode() {
        Ok(Some(m)) => m,
        Ok(None) => {
            prompt.info("MUX query (0x52) returned no mode; MUX switch appears unsupported.");
            return false;
        }
        Err(e) => {
            prompt.info(&format!("MUX query (0x52) failed: {e}"));
            return false;
        }
    };

    prompt.info(&format!(
        "Current GPU MUX mode: {orig:?}. Writing back the SAME mode ({orig:?}) to verify BIOS acceptance without altering your boot mode..."
    ));
    match hw.set_mux_mode(orig) {
        Ok(res) => {
            prompt.info(&format!(
                "BIOS accepted MUX write (return_code={}, reboot_required={}).",
                res.return_code, res.reboot_required
            ));
            prompt.ask_confirm("Confirm GPU MUX control should be enabled for this board+BIOS?")
        }
        Err(e) => {
            prompt.info(&format!("MUX write rejected by BIOS: {e}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use vcontrol_core::control::{MuxMode, FAN_COUNT};
    use vcontrol_core::protocol::ThermalMode;

    use crate::store::test_support::MemoryVerifiedStore;
    use crate::thermal::{FanTableBounds, MuxWriteResult};

    #[derive(Clone)]
    struct FakeVerifyHw {
        calls: Arc<Mutex<Vec<String>>>,
        stall_on_manual: bool,
    }

    impl FakeVerifyHw {
        fn new(stall_on_manual: bool) -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                stall_on_manual,
            }
        }
    }

    impl vcontrol_core::handback::HandbackBackend for FakeVerifyHw {
        fn handback_call(&self, op: u32, _: [u8; 4]) -> Result<Vec<u8>, String> {
            match op {
                0x27 => self.set_max_fan(false)?,
                0x28 => return Ok(vec![0; 4]),
                0x1a => self.calls.lock().unwrap().push("0x1A:auto".into()),
                0x26 => return Ok(vec![0]),
                // Both channels have settled away from the last test target (4800, 3800).
                0x2d => return Ok(vec![28, 30]),
                _ => panic!("unexpected opcode {op:#x}"),
            }
            Ok(vec![])
        }
    }

    impl ThermalHardware for FakeVerifyHw {
        fn read_fan_rpm(&self) -> Result<Vec<u32>, String> {
            let calls = self.calls.lock().unwrap();
            if self.stall_on_manual && calls.last().is_some_and(|c| c.starts_with("0x2E:")) {
                return Ok(vec![0, 3500]);
            }
            if let Some(s) = calls.last().and_then(|s| s.strip_prefix("0x2E:")) {
                return Ok(s.split(',').map(|v| v.parse().unwrap()).collect());
            }
            Ok(vec![3400, 3500])
        }

        fn read_fan_table(&self) -> Result<FanTableBounds, String> {
            Ok(FanTableBounds {
                min_rpm: [2000, 2000],
                max_rpm: [5500, 5500],
                from_bios: true,
            })
        }

        fn read_cpu_temp_c(&self) -> Result<Option<u32>, String> {
            Ok(Some(50))
        }

        fn read_thermal_mode(&self) -> Result<Option<ThermalMode>, String> {
            Ok(Some(ThermalMode::Auto))
        }

        fn set_max_fan(&self, enabled: bool) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("0x27:{enabled}"));
            Ok(())
        }

        fn set_thermal_policy(&self, mode: ThermalMode) -> Result<(), String> {
            self.calls.lock().unwrap().push(format!("0x1A:{mode:?}"));
            Ok(())
        }

        fn set_fan_rpm(&self, rpm: [u32; FAN_COUNT]) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x2E:{},{}", rpm[0], rpm[1]));
            Ok(())
        }

        fn read_gpu_power(&self) -> Result<Option<(GpuPower, u8)>, String> {
            let level = if self
                .calls
                .lock()
                .unwrap()
                .last()
                .is_some_and(|s| s.starts_with("0x22:Extra"))
            {
                GpuPower::Extra
            } else {
                GpuPower::Base
            };
            Ok(Some((level, 87)))
        }

        fn set_gpu_power(&self, level: GpuPower, peak: u8) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x22:{level:?}:{peak}"));
            Ok(())
        }

        fn read_keyboard(&self) -> Result<Option<Keyboard>, String> {
            Ok(Some(Keyboard {
                on: true,
                zones: [[255, 255, 255]; 4],
            }))
        }

        fn set_keyboard(&self, kb: Keyboard) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x20009:on={}:r0={}", kb.on, kb.zones[0][0]));
            Ok(())
        }

        fn read_mux_mode(&self) -> Result<Option<MuxMode>, String> {
            Ok(Some(MuxMode::Hybrid))
        }

        fn set_mux_mode(&self, mode: MuxMode) -> Result<MuxWriteResult, String> {
            self.calls.lock().unwrap().push(format!("0x52:{mode:?}"));
            Ok(MuxWriteResult {
                reboot_required: true,
                return_code: 6,
            })
        }
    }

    struct NoopSleeper;
    impl Sleeper for NoopSleeper {
        fn sleep(&self, _dur: Duration) {}
    }

    struct ScriptedPrompt {
        run_answers: VecDeque<PromptAnswer>,
        confirm_answers: VecDeque<bool>,
    }

    impl VerifyPrompt for ScriptedPrompt {
        fn info(&mut self, _msg: &str) {}
        fn ask_yes_no_quit(&mut self, _prompt: &str) -> PromptAnswer {
            self.run_answers.pop_front().unwrap_or(PromptAnswer::No)
        }
        fn ask_confirm(&mut self, _prompt: &str) -> bool {
            self.confirm_answers.pop_front().unwrap_or(false)
        }
    }

    #[test]
    fn verify_tests_each_feature_always_restores_and_saves_only_confirmed() {
        let hw = FakeVerifyHw::new(false);
        let store = MemoryVerifiedStore::default();
        let mut prompt = ScriptedPrompt {
            run_answers: VecDeque::from([
                PromptAnswer::Yes, // Thermal
                PromptAnswer::Yes, // Fan
                PromptAnswer::Yes, // GpuPower
                PromptAnswer::No,  // Keyboard skipped
                PromptAnswer::Yes, // Mux
            ]),
            confirm_answers: VecDeque::from([
                true,  // Thermal confirmed
                true,  // Fan confirmed
                false, // GpuPower rejected by user
                true,  // Mux confirmed
            ]),
        };

        let rec = run_verify_session(
            &hw,
            &NoopSleeper,
            &store,
            &mut prompt,
            "8BD4",
            "F.32",
            12345,
        )
        .unwrap();

        assert_eq!(
            rec.features,
            vec![Feature::Thermal, Feature::Fan, Feature::Mux]
        );
        assert_eq!(store.load(), Some(rec));

        let calls = hw.calls.lock().unwrap();
        // GPU power restored back to Base even though user rejected confirmation.
        assert!(calls.contains(&"0x22:Extra:87".to_string()));
        assert!(calls.contains(&"0x22:Base:87".to_string()));
        // Thermal and Fan both ended with 3-step Auto handback (0x27:false -> 0x1A:auto).
        assert_eq!(
            calls.iter().filter(|c| c.as_str() == "0x1A:auto").count(),
            2
        );
    }

    #[test]
    fn verify_rejects_fan_feature_when_readback_detects_zero_rpm_stall() {
        let hw = FakeVerifyHw::new(true);
        let store = MemoryVerifiedStore::default();
        let mut prompt = ScriptedPrompt {
            run_answers: VecDeque::from([
                PromptAnswer::No,  // Thermal
                PromptAnswer::Yes, // Fan -> stalls to 0 RPM
                PromptAnswer::Quit,
            ]),
            confirm_answers: VecDeque::from([true]),
        };

        let rec = run_verify_session(
            &hw,
            &NoopSleeper,
            &store,
            &mut prompt,
            "8BD4",
            "F.32",
            12345,
        )
        .unwrap();

        // Fan must NOT be verified when 0 RPM stall occurred, and must still restore Auto.
        assert!(rec.features.is_empty());
        assert!(hw.calls.lock().unwrap().contains(&"0x1A:auto".to_string()));
    }
}
