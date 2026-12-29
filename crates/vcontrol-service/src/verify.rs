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
use crate::thermal::{HANDBACK_SETTLE_DELAY, Sleeper, StdSleeper, ThermalHardware};
use crate::wmi::{DEFAULT_GPU_PEAK_TEMP_C, WmiWorker};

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

pub fn run_verify_cli() -> Result<(), String> {
    if !is_elevated() {
        return Err(
            "`vcontrol-service verify` requires Administrator elevation (run from an elevated terminal)"
                .into(),
        );
    }

    let wmi = WmiWorker::spawn();
    let identity = wmi.read_system_identity()?;
    let store = FileVerifiedStore::default_path();
    let mut prompt = ConsolePrompt;

    let res = run_verify_session(
        &wmi,
        &StdSleeper,
        &store,
        &mut prompt,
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

    let mut verified = Vec::new();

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
    store.save(&record)?;
    Ok(record)
}

fn safe_restore_auto<H: ThermalHardware, S: Sleeper>(hw: &H, sleeper: &S) -> Result<(), String> {
    let r1 = hw.set_max_fan(false);
    sleeper.sleep(HANDBACK_SETTLE_DELAY);
    let r2 = hw.restore_bios_auto_control();
    r1.and(r2)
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

    let stalled_during = max_rpms.as_ref().is_some_and(|r| r.contains(&0));
    let stalled_after = after_rpms.as_ref().is_some_and(|r| r.contains(&0));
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
    let baseline = hw.read_fan_rpm().unwrap_or_default();
    let target = bounds.clamp_rpm([3500, 3500]);
    prompt.info(&format!(
        "Baseline fan RPM: {baseline:?}. Sending manual target {target:?} RPM via 0x2E..."
    ));

    let write_res = hw.set_fan_rpm(target);
    let manual_rpms = if write_res.is_ok() {
        sleeper.sleep(VERIFY_FAN_SETTLE);
        hw.read_fan_rpm().ok()
    } else {
        None
    };

    // ALWAYS restore via 3-step Auto handback (never 0x2E {0,0}).
    let restore_res = safe_restore_auto(hw, sleeper);
    sleeper.sleep(VERIFY_RESTORE_SETTLE);
    let after_rpms = hw.read_fan_rpm().ok();

    if let Err(e) = write_res {
        prompt.info(&format!("0x2E write failed: {e}"));
        return false;
    }
    if let Err(e) = restore_res {
        prompt.info(&format!("WARNING: Auto restore returned error: {e}"));
        return false;
    }

    prompt.info(&format!(
        "Observed RPM -> during manual {target:?}: {manual_rpms:?}, after Auto restore: {after_rpms:?}"
    ));

    let Some(ref measured) = manual_rpms else {
        prompt.info("Could not read back fan RPM via 0x2D; refusing to verify Fan.");
        return false;
    };
    if measured.is_empty() || measured.contains(&0) {
        prompt.info("RPM read-back was empty or showed 0-RPM stall; refusing to verify Fan.");
        return false;
    }
    if after_rpms.as_ref().is_some_and(|r| r.contains(&0)) {
        prompt.info("Fan stalled after Auto restore; refusing to verify Fan.");
        return false;
    }

    prompt.ask_confirm(&format!(
        "Did manual fan speed respond around {target:?} RPM and restore cleanly to Auto?"
    ))
}

fn verify_gpu_power<H: ThermalHardware, P: VerifyPrompt>(hw: &H, prompt: &mut P) -> bool {
    let orig = hw.read_gpu_power().ok().flatten();
    let (orig_level, peak) = orig.unwrap_or((GpuPower::Base, DEFAULT_GPU_PEAK_TEMP_C));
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
    prompt.ask_confirm("Confirm GPU power control (0x22) succeeded and should be enabled?")
}

fn verify_keyboard<H: ThermalHardware, S: Sleeper, P: VerifyPrompt>(
    hw: &H,
    sleeper: &S,
    prompt: &mut P,
) -> bool {
    let orig = hw.read_keyboard().ok().flatten();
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
    use vcontrol_core::control::{FAN_COUNT, MuxMode};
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

    impl ThermalHardware for FakeVerifyHw {
        fn read_fan_rpm(&self) -> Result<Vec<u32>, String> {
            let calls = self.calls.lock().unwrap();
            if self.stall_on_manual && calls.last().is_some_and(|c| c.starts_with("0x2E:")) {
                return Ok(vec![0, 3500]);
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

        fn restore_bios_auto_control(&self) -> Result<(), String> {
            self.calls.lock().unwrap().push("0x1A:auto".into());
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
            Ok(Some((GpuPower::Base, 87)))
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

        assert_eq!(rec.features, vec![Feature::Thermal, Feature::Fan, Feature::Mux]);
        assert_eq!(store.load(), Some(rec));

        let calls = hw.calls.lock().unwrap();
        // GPU power restored back to Base even though user rejected confirmation.
        assert!(calls.contains(&"0x22:Extra:87".to_string()));
        assert!(calls.contains(&"0x22:Base:87".to_string()));
        // Thermal and Fan both ended with 3-step Auto handback (0x27:false -> 0x1A:auto).
        assert_eq!(calls.iter().filter(|c| c.as_str() == "0x1A:auto").count(), 2);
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
