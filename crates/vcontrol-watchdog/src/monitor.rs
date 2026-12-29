//! Watchdog state machine: monitors `%ProgramData%\V-Control\heartbeat` and
//! triggers safe 3-step BIOS Auto handback if the service goes stale while a
//! non-Auto thermal mode or manual/curve fan override is active.
//!
//! Strictly does nothing unless `Thermal` or `Fan` is verified for the live
//! hardware `(board_id, bios_version)` in `boards/*.json` or the admin-only
//! `%ProgramData%\V-Control\verified.json`. Never sends `0x2E`.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vcontrol_core::board::{self, VerifiedFeaturesFile};
use vcontrol_core::control::{FanSetting, Feature};
use vcontrol_core::protocol::{self, ThermalMode};

/// Service writes heartbeat every 1s; >10s without an update is considered stale.
pub const STALE_THRESHOLD_MS: u64 = 10_000;
/// Safe settling delay between `0x27 {0}` and `0x1A` during Auto handback.
pub const HANDBACK_SETTLE_DELAY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeartbeatPayload {
    pub pid: u32,
    pub unix_ms: u64,
    pub board_id: String,
    pub bios_version: String,
    pub mode_changed: bool,
    pub current_mode: Option<ThermalMode>,
    #[serde(default)]
    pub fan_override_active: bool,
    #[serde(default)]
    pub fan_setting: FanSetting,
}

impl HeartbeatPayload {
    pub fn requires_handback(&self) -> bool {
        self.fan_override_active
            || !matches!(self.fan_setting, FanSetting::Auto)
            || (self.mode_changed && self.current_mode != Some(ThermalMode::Auto))
    }
}

pub trait HeartbeatSource: Send + Sync {
    fn read_heartbeat(&self) -> Option<HeartbeatPayload>;
    fn read_verified_features(&self) -> Option<VerifiedFeaturesFile> {
        None
    }
}

pub trait WatchdogHardware: Send + Sync {
    fn set_max_fan_off(&self) -> Result<(), String>;
    fn restore_bios_auto(&self) -> Result<(), String>;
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
    StaleButAuto,
    AlreadyHandled,
    HandbackTriggered,
    HandbackFailed,
}

pub struct WatchdogEngine<S: HeartbeatSource, H: WatchdogHardware, C: Clock> {
    source: S,
    hw: H,
    clock: C,
    hw_board_id: String,
    hw_bios_version: String,
    last_handled_heartbeat_ms: Option<u64>,
}

impl<S: HeartbeatSource, H: WatchdogHardware, C: Clock> WatchdogEngine<S, H, C> {
    pub fn new(
        source: S,
        hw: H,
        clock: C,
        hw_board_id: String,
        hw_bios_version: String,
    ) -> Self {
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
        // Hard gate: MUST do nothing unless Thermal or Fan is verified for live hardware board+BIOS.
        if !self.writes_allowed() {
            return PollOutcome::ReadOnlyNoOp;
        }

        let Some(hb) = self.source.read_heartbeat() else {
            return PollOutcome::NoHeartbeat;
        };

        let now = self.clock.now_unix_ms();
        let age_ms = now.saturating_sub(hb.unix_ms);
        if age_ms <= STALE_THRESHOLD_MS {
            // Fresh heartbeat: clear previous handled marker so future stalls are caught.
            self.last_handled_heartbeat_ms = None;
            return PollOutcome::Fresh;
        }

        // Stale heartbeat: intervene if Max, Performance, Manual, Curve, or thermal override was active.
        if !hb.requires_handback() {
            return PollOutcome::StaleButAuto;
        }

        if self.last_handled_heartbeat_ms == Some(hb.unix_ms) {
            return PollOutcome::AlreadyHandled;
        }

        // Safe 3-step handback: 0x27 {0} -> settle pause -> 0x1A restore Auto (never 0x2E).
        match self.perform_safe_handback() {
            Ok(()) => {
                self.last_handled_heartbeat_ms = Some(hb.unix_ms);
                PollOutcome::HandbackTriggered
            }
            Err(_) => PollOutcome::HandbackFailed,
        }
    }

    fn perform_safe_handback(&self) -> Result<(), String> {
        if !self.writes_allowed() {
            return Ok(());
        }
        self.hw.set_max_fan_off()?;
        self.clock.sleep(HANDBACK_SETTLE_DELAY);
        self.hw.restore_bios_auto()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vcontrol_core::control::CurvePoint;

    #[derive(Clone, Default)]
    struct FakeSource {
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
        fn read_heartbeat(&self) -> Option<HeartbeatPayload> {
            self.hb.lock().unwrap().clone()
        }

        fn read_verified_features(&self) -> Option<VerifiedFeaturesFile> {
            self.verified.lock().unwrap().clone()
        }
    }

    #[derive(Clone, Default)]
    struct FakeHw {
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl FakeHw {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl WatchdogHardware for FakeHw {
        fn set_max_fan_off(&self) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push("0x27:set_max_fan(false)".into());
            Ok(())
        }

        fn restore_bios_auto(&self) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push("0x1A:restore_bios_auto(1)".into());
            Ok(())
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
            pid: 42,
            unix_ms: 1_000,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            mode_changed: true,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: true,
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
            pid: 42,
            unix_ms: 10_000,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            mode_changed: false,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: true,
            fan_setting: FanSetting::Curve {
                points: [vec![p(40, 2000), p(80, 5000)], vec![p(40, 2000), p(80, 5000)]],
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
            pid: 42,
            unix_ms: 1_000,
            board_id: "8BD4".into(),
            bios_version: "F.33".into(),
            mode_changed: true,
            current_mode: Some(ThermalMode::Max),
            fan_override_active: true,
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
    fn stale_heartbeat_in_auto_mode_does_not_write() {
        let src = FakeSource::default();
        src.set_verified("8BD4", "F.32", vec![Feature::Thermal, Feature::Fan]);
        src.set(Some(HeartbeatPayload {
            pid: 42,
            unix_ms: 1_000,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            mode_changed: false,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: false,
            fan_setting: FanSetting::Auto,
        }));
        let hw = FakeHw::default();
        let clock = FakeClock::new(30_000, hw.calls.clone());

        let mut engine = WatchdogEngine::new(src, hw.clone(), clock, "8BD4".into(), "F.32".into());
        assert_eq!(engine.poll_once(), PollOutcome::StaleButAuto);
        assert!(hw.calls().is_empty());
    }
}
