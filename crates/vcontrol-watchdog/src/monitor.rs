//! Restore BIOS Auto on unexpected process death or a stale heartbeat.
//! A crash can precede the heartbeat that would record a new override.
//!
//! Strictly does nothing unless `Thermal` or `Fan` is verified for the live
//! hardware `(board_id, bios_version)` in `boards/*.json` or the admin-only
//! `%ProgramData%\V-Control\verified.json`. Never sends `0x2E`.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vcontrol_core::board::{self, VerifiedFeaturesFile};
use vcontrol_core::control::Feature;
use vcontrol_core::handback::{restore_auto_verified, HandbackBackend};
use vcontrol_core::protocol::{self, Heartbeat as HeartbeatPayload, LifecycleState};

/// Service writes heartbeat every 1s; >10s without an update is considered stale.
pub const STALE_THRESHOLD_MS: u64 = 10_000;

pub trait HeartbeatSource: Send + Sync {
    fn user_shutdown(&self) -> bool;
    fn pid_alive(&self, pid: u32) -> bool;
    fn read_heartbeat(&self) -> Option<HeartbeatPayload>;
    fn read_verified_features(&self) -> Option<VerifiedFeaturesFile> {
        None
    }
}

pub trait Clock: Send + Sync {
    fn now_unix_ms(&self) -> u64;
    fn sleep(&self, dur: Duration);
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_unix_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    fn sleep(&self, dur: Duration) {
        std::thread::sleep(dur);
    }
}

pub struct FileHeartbeatSource {
    heartbeat_path: PathBuf,
    verified_path: PathBuf,
}

impl FileHeartbeatSource {
    pub fn default_path() -> Self {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Self {
            heartbeat_path: base.join(protocol::HEARTBEAT_FILE),
            verified_path: base.join(protocol::VERIFIED_FILE),
        }
    }
}

impl HeartbeatSource for FileHeartbeatSource {
    fn user_shutdown(&self) -> bool {
        let path = self.heartbeat_path.with_file_name(protocol::LIFECYCLE_FILE);
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<LifecycleState>(&b).ok())
            .is_some_and(|state| state.user_shutdown)
    }

    fn pid_alive(&self, pid: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut code = 0;
            let alive =
                GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
            let _ = CloseHandle(handle);
            alive
        }
    }

    fn read_heartbeat(&self) -> Option<HeartbeatPayload> {
        let content = std::fs::read_to_string(&self.heartbeat_path).ok()?;
        serde_json::from_str::<HeartbeatPayload>(&content).ok()
    }

    fn read_verified_features(&self) -> Option<VerifiedFeaturesFile> {
        let content = std::fs::read_to_string(&self.verified_path).ok()?;
        let rec = serde_json::from_str::<VerifiedFeaturesFile>(&content).ok()?;
        (rec.version == 1).then_some(rec)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollOutcome {
    ReadOnlyNoOp,
    NoHeartbeat,
    Fresh,
    UserShutdown,
    IntentionalShutdown,
    AlreadyHandled,
    HandbackTriggered,
    HandbackFailed,
}

pub struct WatchdogEngine<S: HeartbeatSource, H: HandbackBackend, C: Clock> {
    source: S,
    hw: H,
    clock: C,
    hw_board_id: String,
    hw_bios_version: String,
    last_handled_heartbeat_ms: Option<u64>,
}

impl<S: HeartbeatSource, H: HandbackBackend, C: Clock> WatchdogEngine<S, H, C> {
    pub fn new(source: S, hw: H, clock: C, hw_board_id: String, hw_bios_version: String) -> Self {
        Self {
            source,
            hw,
            clock,
            hw_board_id,
            hw_bios_version,
            last_handled_heartbeat_ms: None,
        }
    }

    pub fn writes_allowed(&self) -> bool {
        let local = self.source.read_verified_features();
        let features =
            board::effective_features(&self.hw_board_id, &self.hw_bios_version, local.as_ref());
        features.contains(&Feature::Thermal) || features.contains(&Feature::Fan)
    }

    pub fn poll_once(&mut self) -> PollOutcome {
        // A persistent user shutdown also applies on unverified boards and
        // before the service has ever written a heartbeat.
        if self.source.user_shutdown() {
            return PollOutcome::UserShutdown;
        }
        // Hard gate: MUST do nothing unless Thermal or Fan is verified for live hardware board+BIOS.
        if !self.writes_allowed() {
            return PollOutcome::ReadOnlyNoOp;
        }

        let Some(hb) = self.source.read_heartbeat() else {
            return PollOutcome::NoHeartbeat;
        };

        if hb.clean_exit {
            return PollOutcome::IntentionalShutdown;
        }
        let now = self.clock.now_unix_ms();
        let age_ms = now.saturating_sub(hb.unix_ms);
        if self.source.pid_alive(hb.pid) && age_ms <= STALE_THRESHOLD_MS {
            // Fresh heartbeat: clear previous handled marker so future stalls are caught.
            self.last_handled_heartbeat_ms = None;
            return PollOutcome::Fresh;
        }

        if self.last_handled_heartbeat_ms == Some(hb.unix_ms) {
            return PollOutcome::AlreadyHandled;
        }

        match restore_auto_verified(&self.hw, hb.manual_target(), |d| self.clock.sleep(d)) {
            Ok(()) => {
                self.last_handled_heartbeat_ms = Some(hb.unix_ms);
                PollOutcome::HandbackTriggered
            }
            Err(err) => {
                eprintln!("watchdog handback failed: {err}");
                PollOutcome::HandbackFailed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vcontrol_core::control::{CurvePoint, FanSetting};
    use vcontrol_core::protocol::ThermalMode;

    #[derive(Clone, Default)]
    struct FakeSource {
        dead: bool,
        shutdown: bool,
        hb: Arc<Mutex<Option<HeartbeatPayload>>>,
        verified: Arc<Mutex<Option<VerifiedFeaturesFile>>>,
    }

    impl FakeSource {
        fn set(&self, hb: Option<HeartbeatPayload>) {
            *self.hb.lock().unwrap() = hb;
        }

        fn set_verified(&self, board_id: &str, bios: &str, features: Vec<Feature>) {
            *self.verified.lock().unwrap() = Some(VerifiedFeaturesFile {
                version: 1,
                board_id: board_id.into(),
                bios_version: bios.into(),
                verified_unix_ms: 1,
                features,
            });
        }
    }

    impl HeartbeatSource for FakeSource {
        fn pid_alive(&self, _: u32) -> bool {
            !self.dead
        }
        fn user_shutdown(&self) -> bool {
            self.shutdown
        }

        fn read_heartbeat(&self) -> Option<HeartbeatPayload> {
            self.hb.lock().unwrap().clone()
        }

        fn read_verified_features(&self) -> Option<VerifiedFeaturesFile> {
            self.verified.lock().unwrap().clone()
        }
    }

    #[derive(Clone, Default)]
    struct FakeHw {
        failures: Arc<Mutex<usize>>,
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl FakeHw {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl HandbackBackend for FakeHw {
        fn handback_call(&self, op: u32, payload: [u8; 4]) -> Result<Vec<u8>, String> {
            match op {
                0x27 => self
                    .calls
                    .lock()
                    .unwrap()
                    .push("0x27:set_max_fan(false)".into()),
                0x28 => return Ok(vec![0; 4]),
                0x1a => {
                    assert_eq!(payload, [1, 0, 0, 0]);
                    self.calls
                        .lock()
                        .unwrap()
                        .push("0x1A:restore_bios_auto(1)".into());
                }
                0x26 => return Ok(vec![0]),
                0x2d => {
                    let mut n = self.failures.lock().unwrap();
                    if *n != 0 {
                        *n -= 1;
                        return Err("telemetry failure".into());
                    }
                    return Ok(vec![32, 33]);
                }
                _ => panic!("unexpected opcode {op:#x}"),
            }
            Ok(vec![])
        }
    }

    #[derive(Clone)]
    struct FakeClock {
        now_ms: Arc<Mutex<u64>>,
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl FakeClock {
        fn new(now: u64, calls: Arc<Mutex<Vec<String>>>) -> Self {
            Self {
                now_ms: Arc::new(Mutex::new(now)),
                calls,
            }
        }
    }

    impl Clock for FakeClock {
        fn now_unix_ms(&self) -> u64 {
            *self.now_ms.lock().unwrap()
        }

        fn sleep(&self, dur: Duration) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("sleep:{}ms", dur.as_millis()));
        }
    }

    #[test]
    fn does_nothing_on_unverified_8bd4_even_when_stale_and_manual() {
        let src = FakeSource::default();
        src.set(Some(HeartbeatPayload {
            clean_exit: false,
            pid: 42,
            unix_ms: 1_000,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            mode_changed: true,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: true,
            last_manual_rpm: None,
            fan_setting: FanSetting::Manual { rpm: [3500, 3500] },
        }));
        let hw = FakeHw::default();
        let clock = FakeClock::new(60_000, hw.calls.clone());

        let mut engine = WatchdogEngine::new(src, hw.clone(), clock, "8BD4".into(), "F.32".into());
        assert_eq!(engine.poll_once(), PollOutcome::ReadOnlyNoOp);
        assert!(hw.calls().is_empty());
    }

    #[test]
    fn triggers_safe_three_step_handback_for_stale_manual_and_curve_when_verified() {
        let src = FakeSource::default();
        src.set_verified("8BD4", "F.32", vec![Feature::Fan]);
        let p = |temp_c, rpm| CurvePoint { temp_c, rpm };
        src.set(Some(HeartbeatPayload {
            clean_exit: false,
            pid: 42,
            unix_ms: 10_000,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            mode_changed: false,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: true,
            last_manual_rpm: None,
            fan_setting: FanSetting::Curve {
                points: [
                    vec![p(40, 2000), p(80, 5000)],
                    vec![p(40, 2000), p(80, 5000)],
                ],
            },
        }));
        let hw = FakeHw::default();
        let clock = FakeClock::new(15_000, hw.calls.clone());

        let mut engine = WatchdogEngine::new(
            src.clone(),
            hw.clone(),
            clock.clone(),
            "8BD4".into(),
            "F.32".into(),
        );

        // Fresh -> no handback
        assert_eq!(engine.poll_once(), PollOutcome::Fresh);
        assert!(hw.calls().is_empty());

        // Stale -> 3-step handback
        *clock.now_ms.lock().unwrap() = 25_000;
        assert_eq!(engine.poll_once(), PollOutcome::HandbackTriggered);
        assert_eq!(
            hw.calls(),
            vec![
                "0x27:set_max_fan(false)".to_string(),
                "sleep:250ms".to_string(),
                "0x1A:restore_bios_auto(1)".to_string(),
            ]
        );

        // Same stale heartbeat handled once
        assert_eq!(engine.poll_once(), PollOutcome::AlreadyHandled);
        assert_eq!(hw.calls().len(), 3);
    }

    #[test]
    fn bios_change_invalidates_verified_json_and_disables_watchdog_writes() {
        let src = FakeSource::default();
        src.set_verified("8BD4", "F.32", vec![Feature::Thermal, Feature::Fan]);
        src.set(Some(HeartbeatPayload {
            clean_exit: false,
            pid: 42,
            unix_ms: 1_000,
            board_id: "8BD4".into(),
            bios_version: "F.33".into(),
            mode_changed: true,
            current_mode: Some(ThermalMode::Max),
            fan_override_active: true,
            last_manual_rpm: None,
            fan_setting: FanSetting::Max,
        }));
        let hw = FakeHw::default();
        let clock = FakeClock::new(60_000, hw.calls.clone());

        // Hardware reports BIOS F.33 while verified.json was for F.32 -> strict no-op.
        let mut engine = WatchdogEngine::new(src, hw.clone(), clock, "8BD4".into(), "F.33".into());
        assert_eq!(engine.poll_once(), PollOutcome::ReadOnlyNoOp);
        assert!(hw.calls().is_empty());
    }

    #[test]
    fn intentional_exit_suppresses_dead_or_stale_recovery() {
        for (clean_exit, shutdown, dead, now, expected) in [
            (true, false, true, 30000, PollOutcome::IntentionalShutdown),
            (false, true, true, 30000, PollOutcome::UserShutdown),
            (false, false, false, 11000, PollOutcome::Fresh),
            (false, false, false, 11001, PollOutcome::HandbackTriggered),
            (false, false, true, 1001, PollOutcome::HandbackTriggered),
        ] {
            let src = FakeSource {
                dead,
                shutdown,
                ..Default::default()
            };
            src.set_verified("8BD4", "F.32", vec![Feature::Fan]);
            src.set(Some(HeartbeatPayload {
                clean_exit,
                pid: 42,
                unix_ms: 1000,
                board_id: "8BD4".into(),
                bios_version: "F.32".into(),
                mode_changed: false,
                current_mode: Some(ThermalMode::Auto),
                fan_override_active: false,
                last_manual_rpm: None,
                fan_setting: FanSetting::Auto,
            }));
            let hw = FakeHw::default();
            let clock = FakeClock::new(now, hw.calls.clone());
            let mut engine =
                WatchdogEngine::new(src, hw.clone(), clock, "8BD4".into(), "F.32".into());
            assert_eq!(engine.poll_once(), expected);
            assert_eq!(
                hw.calls().is_empty(),
                expected != PollOutcome::HandbackTriggered
            );
        }
    }

    #[test]
    fn user_shutdown_stops_even_without_heartbeat_or_verified_features() {
        let src = FakeSource {
            shutdown: true,
            ..Default::default()
        };
        let hw = FakeHw::default();
        let clock = FakeClock::new(0, hw.calls.clone());
        let mut engine = WatchdogEngine::new(src, hw.clone(), clock, String::new(), String::new());
        assert_eq!(engine.poll_once(), PollOutcome::UserShutdown);
        assert!(hw.calls().is_empty());
    }

    #[test]
    fn telemetry_failure_retries_and_propagates() {
        for failures in [0, 1, 3] {
            let hw = FakeHw::default();
            *hw.failures.lock().unwrap() = failures;
            let result = restore_auto_verified(&hw, None, |_| {});
            assert_eq!(result.is_err(), failures == 3);
            assert_eq!(hw.calls().len(), 2 * (failures + 1).min(3));
        }
    }
}
