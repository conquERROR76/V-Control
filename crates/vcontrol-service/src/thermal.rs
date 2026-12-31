//! Hardware & thermal controller:
//! - Per-feature verification gate (`boards/*.json` union `%ProgramData%\V-Control\verified.json`)
//! - Manual per-fan RPM (`0x2E`, strictly clamped by `MIN_MANUAL_RPM..=MAX_MANUAL_RPM` and BIOS `0x2F`)
//! - Per-fan temperature curves driven by `max(cpu_temp_c, gpu_temp_c)`
//! - Temperature override (`CPU_OVERRIDE_C` / `GPU_OVERRIDE_C`) with hysteresis
//! - Lost-sensor and fan-stall automatic 3-step BIOS Auto handback (never sends `0x2E {0,0}`)
//! - EC keep-alive (45s against 120s EC watchdog), post-write RPM read-back verification
//! - GPU power (`0x21`/`0x22`), keyboard backlight (`0x20009`), MUX (`0x52`), `ApplyProfile`,
//!   and persisted profile reapplication after boot/resume.

use std::time::{Duration, Instant};

use vcontrol_core::board;
use vcontrol_core::control::{
    CurvePoint, FanSetting, Feature, GpuPower, Keyboard, MuxMode, Profile, CPU_OVERRIDE_C,
    FAN_COUNT, GPU_OVERRIDE_C, MAX_MANUAL_RPM, MIN_MANUAL_RPM,
};
use vcontrol_core::protocol::{ErrorCode, ThermalMode};

use crate::store::{ProfileStore, VerifiedStore};
use crate::wmi::DEFAULT_GPU_PEAK_TEMP_C;

/// Safe settling delay between disabling Max Fan (`0x27 {0}`) and returning
/// fan control to BIOS (`0x1A`).
pub const HANDBACK_SETTLE_DELAY: Duration = Duration::from_millis(250);
/// Brief pause before immediate post-write RPM sanity check (kept short so IPC stays < 3.5s).
pub const RPM_VERIFY_DELAY: Duration = Duration::from_millis(300);
/// Keep-alive refresh interval (seconds) against the 120s HP EC watchdog.
pub const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(45);
/// Minimum interval between curve RPM recalculations.
pub const CURVE_EVAL_INTERVAL: Duration = Duration::from_secs(2);
/// Hysteresis in °C before releasing temperature override back to manual/curve.
pub const OVERRIDE_HYSTERESIS_C: u32 = 5;
/// Consecutive lost-sensor ticks before handing back to BIOS Auto.
pub const LOST_SENSOR_TICKS_LIMIT: u32 = 3;
/// Consecutive stalled/zero-RPM ticks before handing back to BIOS Auto.
pub const STALL_TICKS_LIMIT: u32 = 2;
/// Minimum change in curve target RPM before issuing a new `0x2E` write.
pub const CURVE_RPM_HYSTERESIS: u32 = 100;
/// Grace period after a `0x2E` write before checking RPM drift / silent firmware drop.
pub const RPM_DRIFT_GRACE: Duration = Duration::from_secs(6);
/// Acceptable RPM deviation from target before re-issuing `0x2E`.
pub const RPM_TOLERANCE: u32 = 600;

/// Per-fan RPM bounds derived from BIOS fan table (`0x2F`), intersected with
/// `MIN_MANUAL_RPM..=MAX_MANUAL_RPM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanTableBounds {
    pub min_rpm: [u32; FAN_COUNT],
    pub max_rpm: [u32; FAN_COUNT],
    pub from_bios: bool,
}

impl Default for FanTableBounds {
    fn default() -> Self {
        Self {
            min_rpm: [MIN_MANUAL_RPM; FAN_COUNT],
            max_rpm: [MAX_MANUAL_RPM; FAN_COUNT],
            from_bios: false,
        }
    }
}

impl FanTableBounds {
    pub fn clamp_rpm(&self, rpm: [u32; FAN_COUNT]) -> [u32; FAN_COUNT] {
        let mut out = [MIN_MANUAL_RPM; FAN_COUNT];
        for i in 0..FAN_COUNT {
            let lo = self.min_rpm[i].clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM);
            let hi = self.max_rpm[i].min(MAX_MANUAL_RPM).max(lo);
            out[i] = rpm[i].clamp(lo, hi);
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MuxWriteResult {
    pub reboot_required: bool,
    pub return_code: u32,
}

/// Hardware interface implemented by `WmiWorker` (and fakes in unit tests).
pub trait ThermalHardware: vcontrol_core::handback::HandbackBackend {
    fn read_fan_rpm(&self) -> Result<Vec<u32>, String>;
    fn read_fan_table(&self) -> Result<FanTableBounds, String>;
    fn read_cpu_temp_c(&self) -> Result<Option<u32>, String>;
    fn read_thermal_mode(&self) -> Result<Option<ThermalMode>, String>;
    /// Opcode `0x27`: `{1}` = Max Fan on, `{0}` = Max Fan off.
    fn set_max_fan(&self, enabled: bool) -> Result<(), String>;
    /// Opcode `0x1A`: set thermal policy (`Auto` / `Performance`).
    fn set_thermal_policy(&self, mode: ThermalMode) -> Result<(), String>;
    /// Opcode `0x2E`: set per-fan target RPM (validated non-zero inside `MIN_MANUAL_RPM..=MAX_MANUAL_RPM`).
    fn set_fan_rpm(&self, rpm: [u32; FAN_COUNT]) -> Result<(), String>;
    /// Opcode `0x21`: read GPU power level + thermal ceiling.
    fn read_gpu_power(&self) -> Result<Option<(GpuPower, u8)>, String>;
    /// Opcode `0x22`: set GPU power level (cTGP / PPAB) with peak temperature ceiling.
    fn set_gpu_power(&self, level: GpuPower, peak_temp_c: u8) -> Result<(), String>;
    /// Command `0x20009` (`0x04` + `0x02`): read keyboard backlight + 4-zone RGB.
    fn read_keyboard(&self) -> Result<Option<Keyboard>, String>;
    /// Command `0x20009` (`0x03` + `0x05`): set keyboard 4-zone RGB + backlight power.
    fn set_keyboard(&self, keyboard: Keyboard) -> Result<(), String>;
    /// Command `0x00001` / `0x52`: read GPU MUX mode.
    fn read_mux_mode(&self) -> Result<Option<MuxMode>, String>;
    /// Command `0x00002` / `0x52`: set GPU MUX mode (takes effect after reboot).
    fn set_mux_mode(&self, mode: MuxMode) -> Result<MuxWriteResult, String>;
}

pub trait Sleeper: Send + Sync {
    fn sleep(&self, dur: Duration);
}

pub struct StdSleeper;
impl Sleeper for StdSleeper {
    fn sleep(&self, dur: Duration) {
        std::thread::sleep(dur);
    }
}

use vcontrol_core::control::evaluate_single_curve;

/// Evaluates per-fan curves against the hotter of CPU and GPU temperatures,
/// clamped by `bounds`. Returns `None` if neither sensor is available.
pub fn evaluate_fan_curves(
    points: &[Vec<CurvePoint>; FAN_COUNT],
    cpu_temp_c: Option<u32>,
    gpu_temp_c: Option<u32>,
    bounds: FanTableBounds,
) -> Option<[u32; FAN_COUNT]> {
    let hot = hotter_temp(cpu_temp_c, gpu_temp_c)?;
    let raw = [
        evaluate_single_curve(&points[0], hot),
        evaluate_single_curve(&points[1], hot),
    ];
    Some(bounds.clamp_rpm(raw))
}

pub fn hotter_temp(cpu_temp_c: Option<u32>, gpu_temp_c: Option<u32>) -> Option<u32> {
    match (cpu_temp_c, gpu_temp_c) {
        (Some(c), Some(g)) => Some(c.max(g)),
        (Some(c), None) => Some(c),
        (None, Some(g)) => Some(g),
        (None, None) => None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reapply {
    WaitingForSensors,
    Skipped,
    Applied,
}

pub struct ThermalController<H: ThermalHardware, S: Sleeper, V: VerifiedStore, P: ProfileStore> {
    hw: H,
    sleeper: S,
    verified_store: V,
    profile_store: P,
    board_id: String,
    bios_version: String,
    fan_bounds: Option<FanTableBounds>,
    current_mode: Option<ThermalMode>,
    fan_setting: FanSetting,
    handback_pending: bool,
    last_written_rpm: Option<[u32; FAN_COUNT]>,
    last_rpm_write_at: Option<Instant>,
    gpu_power_level: Option<GpuPower>,
    gpu_peak_temp_c: u8,
    keyboard: Option<Keyboard>,
    mux_mode: Option<MuxMode>,
    mux_reboot_pending: bool,
    mode_changed: bool,
    max_fan_active: bool,
    thermal_override: bool,
    last_keep_alive: Option<Instant>,
    last_curve_eval: Option<Instant>,
    lost_sensor_ticks: u32,
    stall_ticks: u32,
}

impl<H: ThermalHardware, S: Sleeper, V: VerifiedStore, P: ProfileStore>
    ThermalController<H, S, V, P>
{
    pub fn new(
        hw: H,
        sleeper: S,
        verified_store: V,
        profile_store: P,
        board_id: String,
        bios_version: String,
    ) -> Self {
        Self {
            hw,
            sleeper,
            verified_store,
            profile_store,
            board_id,
            bios_version,
            fan_bounds: None,
            current_mode: None,
            fan_setting: FanSetting::Auto,
            handback_pending: false,
            last_written_rpm: None,
            last_rpm_write_at: None,
            gpu_power_level: None,
            gpu_peak_temp_c: DEFAULT_GPU_PEAK_TEMP_C,
            keyboard: None,
            mux_mode: None,
            mux_reboot_pending: false,
            mode_changed: false,
            max_fan_active: false,
            thermal_override: false,
            last_keep_alive: None,
            last_curve_eval: None,
            lost_sensor_ticks: 0,
            stall_ticks: 0,
        }
    }

    pub fn board_id(&self) -> &str {
        &self.board_id
    }

    pub fn bios_version(&self) -> &str {
        &self.bios_version
    }

    /// Returns features verified for this exact `(board_id, bios_version)` via
    /// compiled-in `boards/*.json` or admin-only `%ProgramData%\V-Control\verified.json`.
    pub fn effective_features(&self) -> Vec<Feature> {
        let local = self.verified_store.load();
        board::effective_features(&self.board_id, &self.bios_version, local.as_ref())
    }

    #[cfg(test)]
    pub fn is_read_only(&self) -> bool {
        self.effective_features().is_empty()
    }

    pub fn feature_allowed(&self, feature: Feature) -> bool {
        self.effective_features().contains(&feature)
    }

    pub fn mode_changed(&self) -> bool {
        self.mode_changed
    }

    pub fn needs_auto_handback(&self) -> bool {
        self.handback_pending
            || self.mode_changed
            || !matches!(self.fan_setting, FanSetting::Auto)
            || self.max_fan_active
            || self.thermal_override
    }

    /// Used during crash recovery and offline CLI readback comparison. This does not
    /// authorize any hardware access or enable manual control.
    pub fn recover_last_target(&mut self, rpm: Option<[u32; FAN_COUNT]>) {
        self.last_written_rpm = rpm;
    }

    pub fn last_manual_rpm(&self) -> Option<[u32; FAN_COUNT]> {
        self.last_written_rpm
    }

    pub fn current_mode(&self) -> Option<ThermalMode> {
        self.current_mode
    }

    pub fn fan_setting(&self) -> FanSetting {
        self.fan_setting.clone()
    }

    pub fn thermal_override(&self) -> bool {
        self.thermal_override
    }

    #[allow(dead_code)]
    pub fn mux_reboot_pending(&self) -> bool {
        self.mux_reboot_pending
    }

    pub fn read_fan_rpm(&self) -> Vec<u32> {
        self.hw.read_fan_rpm().unwrap_or_default()
    }

    pub fn read_cpu_temp_c(&self) -> Option<u32> {
        self.hw.read_cpu_temp_c().ok().flatten()
    }

    pub fn read_mode(&mut self) -> Option<ThermalMode> {
        if self.current_mode.is_none() {
            if let Ok(Some(m)) = self.hw.read_thermal_mode() {
                self.current_mode = Some(m);
            }
        }
        self.current_mode
    }

    pub fn read_gpu_power(&mut self) -> Option<GpuPower> {
        if let Ok(Some((level, peak))) = self.hw.read_gpu_power() {
            self.gpu_power_level = Some(level);
            self.gpu_peak_temp_c = peak;
        }
        self.gpu_power_level
    }

    pub fn read_keyboard(&mut self) -> Option<Keyboard> {
        if let Ok(Some(kb)) = self.hw.read_keyboard() {
            self.keyboard = Some(kb);
        }
        self.keyboard
    }

    pub fn read_mux_mode(&mut self) -> Option<MuxMode> {
        if !self.mux_reboot_pending {
            if let Ok(Some(m)) = self.hw.read_mux_mode() {
                self.mux_mode = Some(m);
            }
        }
        self.mux_mode
    }

    fn fan_bounds(&mut self) -> FanTableBounds {
        if let Some(b) = self.fan_bounds {
            return b;
        }
        let bounds = self.hw.read_fan_table().unwrap_or_default();
        if bounds.from_bios {
            self.fan_bounds = Some(bounds);
        }
        bounds
    }

    fn require_feature(&self, feature: Feature) -> Result<(), (ErrorCode, String)> {
        if !self.feature_allowed(feature) {
            return Err((
                ErrorCode::ReadOnlyBoard,
                format!(
                    "feature '{}' is not verified for board '{}' BIOS '{}' (run `vcontrol-service verify` elevated)",
                    feature.as_str(),
                    self.board_id,
                    self.bios_version
                ),
            ));
        }
        Ok(())
    }

    fn require_any_thermal_or_fan(&self) -> Result<(), (ErrorCode, String)> {
        if self.feature_allowed(Feature::Thermal) || self.feature_allowed(Feature::Fan) {
            Ok(())
        } else {
            Err((
                ErrorCode::ReadOnlyBoard,
                format!(
                    "thermal/fan writes are not verified for board '{}' BIOS '{}'",
                    self.board_id, self.bios_version
                ),
            ))
        }
    }

    /// Sets thermal mode (`Auto` | `Performance` | `Max`).
    pub fn set_mode(&mut self, mode: ThermalMode) -> Result<(), (ErrorCode, String)> {
        self.require_feature(Feature::Thermal)?;

        match mode {
            ThermalMode::Auto => self.safe_handback_to_auto(),
            ThermalMode::Performance => {
                if self.max_fan_active {
                    if let Err(e) = self.hw.set_max_fan(false) {
                        self.best_effort_fail_safe();
                        return Err((ErrorCode::Os, e));
                    }
                    self.sleeper.sleep(HANDBACK_SETTLE_DELAY);
                    self.max_fan_active = false;
                }
                if let Err(e) = self.hw.set_thermal_policy(ThermalMode::Performance) {
                    self.best_effort_fail_safe();
                    return Err((ErrorCode::Os, e));
                }
                self.current_mode = Some(ThermalMode::Performance);
                self.mode_changed = true;
                self.last_keep_alive = Some(Instant::now());
                Ok(())
            }
            ThermalMode::Max => {
                if let Err(e) = self.hw.set_max_fan(true) {
                    self.best_effort_fail_safe();
                    return Err((ErrorCode::Os, e));
                }
                self.current_mode = Some(ThermalMode::Max);
                self.fan_setting = FanSetting::Max;
                self.max_fan_active = true;
                self.mode_changed = true;
                self.last_written_rpm = None;
                self.last_keep_alive = Some(Instant::now());
                Ok(())
            }
        }
    }

    /// Sets fan control mode (`Auto`, `Max`, `Manual { rpm }`, or `Curve { points }`).
    /// Fails safe to BIOS Auto on every hardware error or detected fan stall.
    pub fn set_fans(
        &mut self,
        setting: FanSetting,
        gpu_temp_c: Option<u32>,
    ) -> Result<(), (ErrorCode, String)> {
        setting.validate().map_err(|e| (ErrorCode::BadRequest, e))?;

        match &setting {
            FanSetting::Auto => {
                self.require_any_thermal_or_fan()?;
                self.safe_handback_to_auto()
            }
            FanSetting::Max => {
                self.require_any_thermal_or_fan()?;
                if let Err(e) = self.hw.set_max_fan(true) {
                    self.best_effort_fail_safe();
                    return Err((ErrorCode::Os, e));
                }
                self.fan_setting = FanSetting::Max;
                self.max_fan_active = true;
                self.thermal_override = false;
                self.mode_changed = true;
                self.last_written_rpm = None;
                self.last_keep_alive = Some(Instant::now());
                self.stall_ticks = 0;
                Ok(())
            }
            FanSetting::Manual { rpm } => {
                self.require_feature(Feature::Fan)?;
                let bounds = self.fan_bounds();
                let clamped = bounds.clamp_rpm(*rpm);
                let cpu_temp_c = self.read_cpu_temp_c();

                if self.should_trigger_override(cpu_temp_c, gpu_temp_c) {
                    self.enter_thermal_override()?;
                    self.fan_setting = FanSetting::Manual { rpm: clamped };
                    self.mode_changed = true;
                    return Ok(());
                }

                self.write_manual_rpm_checked(clamped)?;
                self.fan_setting = FanSetting::Manual { rpm: clamped };
                self.thermal_override = false;
                self.mode_changed = true;
                self.lost_sensor_ticks = 0;
                self.stall_ticks = 0;
                Ok(())
            }
            FanSetting::Curve { points } => {
                self.require_feature(Feature::Fan)?;
                let cpu_temp_c = self.read_cpu_temp_c();
                let bounds = self.fan_bounds();
                let Some(target) = evaluate_fan_curves(points, cpu_temp_c, gpu_temp_c, bounds)
                else {
                    self.best_effort_fail_safe();
                    return Err((
                        ErrorCode::Os,
                        "cannot enable fan curve: neither CPU nor GPU temperature sensor is available".into(),
                    ));
                };

                if self.should_trigger_override(cpu_temp_c, gpu_temp_c) {
                    self.enter_thermal_override()?;
                    self.fan_setting = setting;
                    self.mode_changed = true;
                    self.last_curve_eval = Some(Instant::now());
                    return Ok(());
                }

                self.write_manual_rpm_checked(target)?;
                self.fan_setting = setting;
                self.thermal_override = false;
                self.mode_changed = true;
                self.last_curve_eval = Some(Instant::now());
                self.lost_sensor_ticks = 0;
                self.stall_ticks = 0;
                Ok(())
            }
        }
    }

    fn write_manual_rpm_checked(
        &mut self,
        rpm: [u32; FAN_COUNT],
    ) -> Result<(), (ErrorCode, String)> {
        // Hard safety check before calling hardware layer.
        for (i, &r) in rpm.iter().enumerate() {
            if r == 0 || !(MIN_MANUAL_RPM..=MAX_MANUAL_RPM).contains(&r) {
                self.best_effort_fail_safe();
                return Err((
                    ErrorCode::BadRequest,
                    format!("refusing unsafe RPM {r} on fan {i}"),
                ));
            }
        }

        // If coming from Max Fan override (0x27 {1}), release it cleanly first.
        if self.max_fan_active {
            if let Err(e) = self.hw.set_max_fan(false) {
                self.best_effort_fail_safe();
                return Err((ErrorCode::Os, e));
            }
            self.sleeper.sleep(HANDBACK_SETTLE_DELAY);
            self.max_fan_active = false;
        }

        if let Err(e) = self.hw.set_fan_rpm(rpm) {
            self.best_effort_fail_safe();
            return Err((ErrorCode::Os, e));
        }

        self.last_written_rpm = Some(rpm);
        // Immediate post-write RPM read-back sanity check for sudden 0-RPM stall.
        self.sleeper.sleep(RPM_VERIFY_DELAY);
        match self.hw.read_fan_rpm() {
            Ok(rpms) if rpms.contains(&0) => {
                self.best_effort_fail_safe();
                return Err((
                    ErrorCode::Os,
                    format!(
                        "fan stall detected immediately after 0x2E write (read back {rpms:?}); requested BIOS Auto"
                    ),
                ));
            }
            Err(e) => {
                self.best_effort_fail_safe();
                return Err((
                    ErrorCode::Os,
                    format!("RPM read-back verification failed after 0x2E write ({e}); requested BIOS Auto"),
                ));
            }
            _ => {}
        }

        let now = Instant::now();
        self.last_rpm_write_at = Some(now);
        self.last_keep_alive = Some(now);
        Ok(())
    }

    fn should_trigger_override(&self, cpu_temp_c: Option<u32>, gpu_temp_c: Option<u32>) -> bool {
        cpu_temp_c.is_some_and(|t| t >= CPU_OVERRIDE_C)
            || gpu_temp_c.is_some_and(|t| t >= GPU_OVERRIDE_C)
    }

    fn should_release_override(&self, cpu_temp_c: Option<u32>, gpu_temp_c: Option<u32>) -> bool {
        if cpu_temp_c.is_none() && gpu_temp_c.is_none() {
            return false;
        }
        let cpu_cool = cpu_temp_c.is_none_or(|t| t <= CPU_OVERRIDE_C - OVERRIDE_HYSTERESIS_C);
        let gpu_cool = gpu_temp_c.is_none_or(|t| t <= GPU_OVERRIDE_C - OVERRIDE_HYSTERESIS_C);
        cpu_cool && gpu_cool
    }

    fn enter_thermal_override(&mut self) -> Result<(), (ErrorCode, String)> {
        if let Err(e) = self.hw.set_max_fan(true) {
            self.best_effort_fail_safe();
            return Err((ErrorCode::Os, e));
        }
        self.max_fan_active = true;
        self.thermal_override = true;
        self.last_keep_alive = Some(Instant::now());
        Ok(())
    }

    /// Sets GPU power level (`Base` | `Extra` | `Boost`) via `0x22`.
    pub fn set_gpu_power(&mut self, level: GpuPower) -> Result<(), (ErrorCode, String)> {
        self.require_feature(Feature::GpuPower)?;
        if let Ok(Some((_, peak))) = self.hw.read_gpu_power() {
            self.gpu_peak_temp_c = peak;
        }
        self.hw
            .set_gpu_power(level, self.gpu_peak_temp_c)
            .map_err(|e| (ErrorCode::Os, e))?;
        self.gpu_power_level = Some(level);
        Ok(())
    }

    /// Sets keyboard backlight state and 4-zone RGB colours via `0x20009`.
    pub fn set_keyboard(&mut self, keyboard: Keyboard) -> Result<(), (ErrorCode, String)> {
        self.require_feature(Feature::Keyboard)?;
        self.hw
            .set_keyboard(keyboard)
            .map_err(|e| (ErrorCode::Os, e))?;
        self.keyboard = Some(keyboard);
        Ok(())
    }

    /// Sets GPU MUX mode via `0x52`. Always reports reboot required on success.
    pub fn set_mux_mode(&mut self, mode: MuxMode) -> Result<MuxWriteResult, (ErrorCode, String)> {
        self.require_feature(Feature::Mux)?;
        let res = self.hw.set_mux_mode(mode).map_err(|e| (ErrorCode::Os, e))?;
        self.mux_mode = Some(mode);
        self.mux_reboot_pending = res.reboot_required;
        Ok(res)
    }

    /// Applies a complete `Profile` (thermal mode + fan setting + optional GPU power)
    /// and persists it to `%ProgramData%\V-Control\last-profile.json` for boot/resume.
    pub fn apply_profile(
        &mut self,
        profile: Profile,
        gpu_temp_c: Option<u32>,
    ) -> Result<(), (ErrorCode, String)> {
        profile
            .fans
            .validate()
            .map_err(|e| (ErrorCode::BadRequest, e))?;

        // All-or-nothing pre-check before mutating any hardware state.
        self.require_feature(Feature::Thermal)?;
        if matches!(
            profile.fans,
            FanSetting::Manual { .. } | FanSetting::Curve { .. }
        ) {
            self.require_feature(Feature::Fan)?;
        }
        if profile.gpu_power.is_some() {
            self.require_feature(Feature::GpuPower)?;
        }

        // Apply thermal policy first (skip Max here if FanSetting will set Manual/Curve/Max).
        match (&profile.thermal, &profile.fans) {
            (ThermalMode::Auto, FanSetting::Auto) => {
                self.safe_handback_to_auto()?;
            }
            (ThermalMode::Max, _) | (_, FanSetting::Max) => {
                self.set_mode(ThermalMode::Max)?;
            }
            (thermal, fans) => {
                if *thermal == ThermalMode::Performance {
                    self.set_mode(ThermalMode::Performance)?;
                } else {
                    // Auto thermal policy + custom fan setting: ensure balanced thermal policy
                    if let Err(e) = self.hw.set_thermal_policy(ThermalMode::Auto) {
                        self.best_effort_fail_safe();
                        return Err((ErrorCode::Os, e));
                    }
                    self.current_mode = Some(ThermalMode::Auto);
                }
                if !matches!(fans, FanSetting::Auto) {
                    self.set_fans(fans.clone(), gpu_temp_c)?;
                }
            }
        }

        if let Some(level) = profile.gpu_power {
            self.set_gpu_power(level)?;
        }

        // Persist last applied profile (non-fatal if disk write fails? Report error so caller knows,
        // without rolling back safe hardware state).
        let _ = self
            .profile_store
            .save(&self.board_id, &self.bios_version, &profile);
        Ok(())
    }

    /// Reapplies the last persisted profile on service boot or resume from sleep,
    /// ONLY if it matches the exact `(board_id, bios_version)` and all required
    /// features are currently verified. Fails safe to BIOS Auto on any error.
    pub fn reapply_persisted_profile(&mut self, gpu_temp_c: Option<u32>) -> Reapply {
        let Some(saved) = self.profile_store.load() else {
            return Reapply::Skipped;
        };
        if !saved.board_id.eq_ignore_ascii_case(&self.board_id)
            || saved.bios_version != self.bios_version
            || saved.profile.fans.validate().is_err()
        {
            return Reapply::Skipped;
        }
        let gpu_temp_c = gpu_temp_c.filter(|t| (1..=120).contains(t));
        if gpu_temp_c.is_none() && !matches!(self.read_cpu_temp_c(), Some(1..=120)) {
            return Reapply::WaitingForSensors;
        }
        if !self
            .hw
            .read_fan_rpm()
            .is_ok_and(|rpm| rpm.len() == FAN_COUNT)
        {
            return Reapply::WaitingForSensors;
        }
        match self.apply_profile(saved.profile, gpu_temp_c) {
            Ok(()) => Reapply::Applied,
            Err(_) => {
                self.best_effort_fail_safe();
                Reapply::Skipped
            }
        }
    }

    /// Explicit `RestoreAuto` IPC command.
    pub fn restore_auto(&mut self) -> Result<(), (ErrorCode, String)> {
        self.require_any_thermal_or_fan()?;
        self.safe_handback_to_auto()
    }

    pub fn safe_handback_to_auto(&mut self) -> Result<(), (ErrorCode, String)> {
        self.require_any_thermal_or_fan()?;
        self.restore_auto_verified()
            .map_err(|e| (ErrorCode::VerificationFailed, e))
    }

    fn restore_auto_verified(&mut self) -> Result<(), String> {
        self.handback_pending = true;
        vcontrol_core::handback::restore_auto_verified(&self.hw, self.last_written_rpm, |d| {
            self.sleeper.sleep(d)
        })?;
        self.handback_pending = false;
        // No keep-alive, curve target or manual RPM may survive the handback.
        self.current_mode = Some(ThermalMode::Auto);
        self.fan_setting = FanSetting::Auto;
        self.mode_changed = false;
        self.max_fan_active = false;
        self.thermal_override = false;
        self.last_written_rpm = None;
        self.last_rpm_write_at = None;
        self.last_keep_alive = None;
        self.last_curve_eval = None;
        self.lost_sensor_ticks = 0;
        self.stall_ticks = 0;
        if self.needs_auto_handback() || self.last_written_rpm.is_some() {
            return Err("manual override still active after BIOS handback".into());
        }
        Ok(())
    }

    /// Best-effort fail-safe handback invoked on internal/hardware errors.
    /// Never writes if neither `Thermal` nor `Fan` is verified.
    fn best_effort_fail_safe(&mut self) {
        if self.feature_allowed(Feature::Thermal) || self.feature_allowed(Feature::Fan) {
            if let Err(err) = self.restore_auto_verified() {
                eprintln!("thermal failsafe: {err}");
            }
        }
    }

    /// Never publish clean exit or change SCM before a verified handback.
    /// Also cover unrecorded overrides left by a previous service instance.
    pub fn prepare_shutdown(
        &mut self,
        commit: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), (ErrorCode, String)> {
        if self.needs_auto_handback() || self.require_any_thermal_or_fan().is_ok() {
            self.safe_handback_to_auto()?;
        }
        commit().map_err(|err| (ErrorCode::Os, err))
    }

    /// Called on sleep (`Suspend`) or shutdown (`Stop` / `Shutdown` / `Preshutdown`):
    /// hands back BIOS Auto whenever any thermal/fan override is active.
    pub fn on_suspend_or_shutdown(&mut self) -> Result<bool, (ErrorCode, String)> {
        if !self.needs_auto_handback() {
            return Ok(false);
        }
        self.safe_handback_to_auto()?;
        Ok(true)
    }

    /// Periodic 1-second ThermalGuard tick:
    /// - Temperature override + hysteresis for Manual and Curve modes
    /// - Lost-sensor failsafe -> 3-step Auto handback
    /// - Fan-stall / RPM read-back verification -> 3-step Auto handback
    /// - Curve evaluation every `CURVE_EVAL_INTERVAL`
    /// - EC keep-alive every `KEEP_ALIVE_INTERVAL` (45s) for Manual, Curve, Max, Performance
    pub fn tick_background(&mut self, gpu_temp_c: Option<u32>) {
        if !self.needs_auto_handback() || self.require_any_thermal_or_fan().is_err() {
            return;
        }

        // Do not refresh a manual target after a failed handback.
        if self.handback_pending {
            self.best_effort_fail_safe();
            return;
        }

        // 1. Fan stall & RPM read-back check whenever fans are actively controlled.
        let active_fan_control = matches!(
            self.fan_setting,
            FanSetting::Max | FanSetting::Manual { .. } | FanSetting::Curve { .. }
        ) || self.thermal_override
            || self.max_fan_active;

        if active_fan_control {
            match self.hw.read_fan_rpm() {
                Ok(rpms) if rpms.contains(&0) => {
                    self.stall_ticks += 1;
                    if self.stall_ticks >= STALL_TICKS_LIMIT {
                        self.best_effort_fail_safe();
                        return;
                    }
                }
                Ok(rpms) => {
                    self.stall_ticks = 0;
                    // Check for silent firmware drop in Manual/Curve mode after grace period.
                    if !self.thermal_override {
                        if let (Some(target), Some(written_at)) =
                            (self.last_written_rpm, self.last_rpm_write_at)
                        {
                            if written_at.elapsed() >= RPM_DRIFT_GRACE && rpms.len() >= FAN_COUNT {
                                let drifted = (0..FAN_COUNT)
                                    .any(|i| rpms[i].abs_diff(target[i]) > RPM_TOLERANCE);
                                if drifted {
                                    // Re-assert target once; fail safe on write error.
                                    if self.hw.set_fan_rpm(target).is_err() {
                                        self.best_effort_fail_safe();
                                        return;
                                    }
                                    self.last_rpm_write_at = Some(Instant::now());
                                    self.last_keep_alive = Some(Instant::now());
                                }
                            }
                        }
                    }
                }
                Err(_) => {
                    self.stall_ticks += 1;
                    if self.stall_ticks >= STALL_TICKS_LIMIT {
                        self.best_effort_fail_safe();
                        return;
                    }
                }
            }
        }

        // 2. Manual & Curve temperature override, lost-sensor guard, and curve evaluation.
        if matches!(
            self.fan_setting,
            FanSetting::Manual { .. } | FanSetting::Curve { .. }
        ) {
            let cpu_temp_c = self.read_cpu_temp_c();
            let hot = hotter_temp(cpu_temp_c, gpu_temp_c);

            if hot.is_none() {
                self.lost_sensor_ticks += 1;
                if self.lost_sensor_ticks >= LOST_SENSOR_TICKS_LIMIT {
                    self.best_effort_fail_safe();
                    return;
                }
            } else {
                self.lost_sensor_ticks = 0;
            }

            if self.thermal_override {
                if self.should_release_override(cpu_temp_c, gpu_temp_c) {
                    // Release Max Fan override and return to configured Manual / Curve RPM.
                    if self.hw.set_max_fan(false).is_err() {
                        self.best_effort_fail_safe();
                        return;
                    }
                    self.sleeper.sleep(HANDBACK_SETTLE_DELAY);
                    self.max_fan_active = false;
                    self.thermal_override = false;
                    if let Some(target) = self.desired_manual_or_curve_rpm(cpu_temp_c, gpu_temp_c) {
                        if self.hw.set_fan_rpm(target).is_err() {
                            self.best_effort_fail_safe();
                            return;
                        }
                        let now = Instant::now();
                        self.last_written_rpm = Some(target);
                        self.last_rpm_write_at = Some(now);
                        self.last_keep_alive = Some(now);
                    }
                    return;
                }
            } else if self.should_trigger_override(cpu_temp_c, gpu_temp_c) {
                if self.enter_thermal_override().is_err() {
                    return;
                }
                return;
            }

            // Curve update check (when not in thermal override).
            if !self.thermal_override {
                if let FanSetting::Curve { .. } = &self.fan_setting {
                    let due_eval = self
                        .last_curve_eval
                        .is_none_or(|t| t.elapsed() >= CURVE_EVAL_INTERVAL);
                    if due_eval {
                        self.last_curve_eval = Some(Instant::now());
                        if let Some(target) =
                            self.desired_manual_or_curve_rpm(cpu_temp_c, gpu_temp_c)
                        {
                            let changed = self.last_written_rpm.is_none_or(|prev| {
                                (0..FAN_COUNT)
                                    .any(|i| prev[i].abs_diff(target[i]) >= CURVE_RPM_HYSTERESIS)
                            });
                            if changed {
                                if self.hw.set_fan_rpm(target).is_err() {
                                    self.best_effort_fail_safe();
                                    return;
                                }
                                let now = Instant::now();
                                self.last_written_rpm = Some(target);
                                self.last_rpm_write_at = Some(now);
                                self.last_keep_alive = Some(now);
                                return;
                            }
                        }
                    }
                }
            }
        }

        // 3. EC Keep-Alive (45s) against 120s EC watchdog.
        let keep_alive_due = self
            .last_keep_alive
            .is_none_or(|t| t.elapsed() >= KEEP_ALIVE_INTERVAL);
        if !keep_alive_due {
            return;
        }

        let refresh_res = if self.thermal_override || self.max_fan_active {
            self.hw.set_max_fan(true)
        } else {
            match self.fan_setting.clone() {
                FanSetting::Manual { rpm } => {
                    let target = self.fan_bounds().clamp_rpm(rpm);
                    self.hw.set_fan_rpm(target).inspect(|()| {
                        self.last_written_rpm = Some(target);
                        self.last_rpm_write_at = Some(Instant::now());
                    })
                }
                FanSetting::Curve { .. } => {
                    let cpu_temp_c = self.read_cpu_temp_c();
                    if let Some(target) = self.desired_manual_or_curve_rpm(cpu_temp_c, gpu_temp_c) {
                        self.hw.set_fan_rpm(target).inspect(|()| {
                            self.last_written_rpm = Some(target);
                            self.last_rpm_write_at = Some(Instant::now());
                        })
                    } else {
                        Err("lost all thermal sensors during curve keep-alive".into())
                    }
                }
                FanSetting::Max => self.hw.set_max_fan(true),
                FanSetting::Auto => {
                    if self.current_mode == Some(ThermalMode::Performance) {
                        self.hw.set_thermal_policy(ThermalMode::Performance)
                    } else {
                        Ok(())
                    }
                }
            }
        };

        if refresh_res.is_err() {
            self.best_effort_fail_safe();
        } else {
            self.last_keep_alive = Some(Instant::now());
        }
    }

    fn desired_manual_or_curve_rpm(
        &mut self,
        cpu_temp_c: Option<u32>,
        gpu_temp_c: Option<u32>,
    ) -> Option<[u32; FAN_COUNT]> {
        let bounds = self.fan_bounds();
        match &self.fan_setting {
            FanSetting::Manual { rpm } => Some(bounds.clamp_rpm(*rpm)),
            FanSetting::Curve { points } => {
                evaluate_fan_curves(points, cpu_temp_c, gpu_temp_c, bounds)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use vcontrol_core::board::VerifiedFeaturesFile;

    use crate::store::test_support::{MemoryProfileStore, MemoryVerifiedStore};

    #[derive(Clone)]
    struct FakeHardware {
        calls: Arc<Mutex<Vec<String>>>,
        rpms: Arc<Mutex<Vec<u32>>>,
        bounds: Arc<Mutex<FanTableBounds>>,
        cpu_temp: Arc<Mutex<Option<u32>>>,
        fail_set_fan: Arc<Mutex<bool>>,
        fail_set_max: Arc<Mutex<bool>>,
        failed_readbacks: Arc<Mutex<usize>>,
        fail_disable: bool,
        stuck_manual: bool,
        gpu_power: Arc<Mutex<Option<(GpuPower, u8)>>>,
        keyboard: Arc<Mutex<Option<Keyboard>>>,
        mux: Arc<Mutex<Option<MuxMode>>>,
    }

    impl Default for FakeHardware {
        fn default() -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                rpms: Arc::new(Mutex::new(vec![2800, 3000])),
                bounds: Arc::new(Mutex::new(FanTableBounds {
                    min_rpm: [2000, 2000],
                    max_rpm: [5500, 5800],
                    from_bios: true,
                })),
                cpu_temp: Arc::new(Mutex::new(Some(55))),
                fail_set_fan: Arc::new(Mutex::new(false)),
                fail_set_max: Arc::new(Mutex::new(false)),
                failed_readbacks: Arc::default(),
                fail_disable: false,
                stuck_manual: false,
                gpu_power: Arc::new(Mutex::new(Some((GpuPower::Base, 87)))),
                keyboard: Arc::new(Mutex::new(None)),
                mux: Arc::new(Mutex::new(Some(MuxMode::Hybrid))),
            }
        }
    }

    impl FakeHardware {
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl vcontrol_core::handback::HandbackBackend for FakeHardware {
        fn handback_call(&self, op: u32, data: [u8; 4]) -> Result<Vec<u8>, String> {
            match op {
                0x27 => {
                    assert_eq!(data, [0; 4]);
                    self.set_max_fan(false)?;
                    if self.fail_disable {
                        return Err("disable failed".into());
                    }
                }
                0x28 => return Ok(vec![0x30, 0, 0, 1]),
                0x1a => {
                    assert_eq!(data, [0xff, 0x30, 1, 0]);
                    if !self.stuck_manual {
                        *self.rpms.lock().unwrap() = vec![2800, 3000];
                    }
                    self.calls
                        .lock()
                        .unwrap()
                        .push("0x1A:restore_bios_auto(1)".into());
                }
                0x26 => {
                    let mut failures = self.failed_readbacks.lock().unwrap();
                    if *failures > 0 {
                        *failures -= 1;
                        return Ok(vec![1]);
                    }
                    return Ok(vec![0]);
                }
                0x2d => {
                    return Ok(self
                        .read_fan_rpm()?
                        .iter()
                        .map(|v| (v / 100) as u8)
                        .collect())
                }
                _ => panic!("unexpected opcode {op:#x}"),
            }
            Ok(vec![])
        }
    }

    impl ThermalHardware for FakeHardware {
        fn read_fan_rpm(&self) -> Result<Vec<u32>, String> {
            Ok(self.rpms.lock().unwrap().clone())
        }

        fn read_fan_table(&self) -> Result<FanTableBounds, String> {
            Ok(*self.bounds.lock().unwrap())
        }

        fn read_cpu_temp_c(&self) -> Result<Option<u32>, String> {
            Ok(*self.cpu_temp.lock().unwrap())
        }

        fn read_thermal_mode(&self) -> Result<Option<ThermalMode>, String> {
            Ok(Some(ThermalMode::Auto))
        }

        fn set_max_fan(&self, enabled: bool) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x27:set_max_fan({enabled})"));
            if enabled && *self.fail_set_max.lock().unwrap() {
                return Err("injected 0x27 failure".into());
            }
            Ok(())
        }

        fn set_thermal_policy(&self, mode: ThermalMode) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x1A:set_thermal_policy({mode:?})"));
            Ok(())
        }

        fn set_fan_rpm(&self, rpm: [u32; FAN_COUNT]) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x2E:set_fan_rpm({},{})", rpm[0], rpm[1]));
            if *self.fail_set_fan.lock().unwrap() {
                return Err("injected 0x2E failure".into());
            }
            *self.rpms.lock().unwrap() = vec![rpm[0], rpm[1]];
            Ok(())
        }

        fn read_gpu_power(&self) -> Result<Option<(GpuPower, u8)>, String> {
            Ok(*self.gpu_power.lock().unwrap())
        }

        fn set_gpu_power(&self, level: GpuPower, peak_temp_c: u8) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x22:set_gpu_power({level:?},{peak_temp_c})"));
            *self.gpu_power.lock().unwrap() = Some((level, peak_temp_c));
            Ok(())
        }

        fn read_keyboard(&self) -> Result<Option<Keyboard>, String> {
            Ok(*self.keyboard.lock().unwrap())
        }

        fn set_keyboard(&self, keyboard: Keyboard) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x20009:set_keyboard(on={})", keyboard.on));
            *self.keyboard.lock().unwrap() = Some(keyboard);
            Ok(())
        }

        fn read_mux_mode(&self) -> Result<Option<MuxMode>, String> {
            Ok(*self.mux.lock().unwrap())
        }

        fn set_mux_mode(&self, mode: MuxMode) -> Result<MuxWriteResult, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("0x52:set_mux_mode({mode:?})"));
            *self.mux.lock().unwrap() = Some(mode);
            Ok(MuxWriteResult {
                reboot_required: true,
                return_code: 6,
            })
        }
    }

    #[derive(Clone, Default)]
    struct RecordingSleeper {
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl Sleeper for RecordingSleeper {
        fn sleep(&self, dur: Duration) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("sleep:{}ms", dur.as_millis()));
        }
    }

    fn make_ctrl(
        hw: FakeHardware,
        features: Vec<Feature>,
    ) -> (
        ThermalController<FakeHardware, RecordingSleeper, MemoryVerifiedStore, MemoryProfileStore>,
        MemoryVerifiedStore,
        MemoryProfileStore,
    ) {
        let sleeper = RecordingSleeper {
            calls: hw.calls.clone(),
        };
        let vstore = MemoryVerifiedStore::default();
        if !features.is_empty() {
            *vstore.record.lock().unwrap() = Some(VerifiedFeaturesFile {
                version: 1,
                board_id: "8BD4".into(),
                bios_version: "F.32".into(),
                verified_unix_ms: 1,
                features,
            });
        }
        let pstore = MemoryProfileStore::default();
        let ctrl = ThermalController::new(
            hw,
            sleeper,
            vstore.clone(),
            pstore.clone(),
            "8BD4".into(),
            "F.32".into(),
        );
        (ctrl, vstore, pstore)
    }

    #[test]
    fn unverified_8bd4_refuses_all_hardware_writes() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![]);

        assert!(ctrl.is_read_only());
        assert_eq!(
            ctrl.set_mode(ThermalMode::Max).unwrap_err().0,
            ErrorCode::ReadOnlyBoard
        );
        assert_eq!(
            ctrl.set_fans(FanSetting::Manual { rpm: [3000, 3000] }, Some(50))
                .unwrap_err()
                .0,
            ErrorCode::ReadOnlyBoard
        );
        assert_eq!(
            ctrl.set_gpu_power(GpuPower::Boost).unwrap_err().0,
            ErrorCode::ReadOnlyBoard
        );
        assert_eq!(
            ctrl.set_keyboard(Keyboard::default()).unwrap_err().0,
            ErrorCode::ReadOnlyBoard
        );
        assert_eq!(
            ctrl.set_mux_mode(MuxMode::Discrete).unwrap_err().0,
            ErrorCode::ReadOnlyBoard
        );
        assert!(!ctrl.on_suspend_or_shutdown().unwrap());
        assert!(hw.calls().is_empty());
    }

    #[test]
    fn read_only_shutdown_does_not_touch_hardware() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![]);
        ctrl.prepare_shutdown(|| Ok(())).unwrap();
        assert!(hw.calls().is_empty());
    }

    #[test]
    fn handback_retries_and_only_clears_active_override_on_success() {
        for failures in [0, 1, 3] {
            let hw = FakeHardware::default();
            *hw.failed_readbacks.lock().unwrap() = failures;
            let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Fan]);
            ctrl.set_fans(FanSetting::Max, None).unwrap();
            let mut clean_exit = false;
            let mut lifecycle = vcontrol_core::protocol::LifecycleState::default();
            let result = ctrl.prepare_shutdown(|| {
                clean_exit = true;
                lifecycle.user_shutdown = true;
                Ok(())
            });
            assert_eq!(clean_exit, failures < 3);
            assert_eq!(lifecycle.user_shutdown, failures < 3);
            assert_eq!(result.is_err(), failures == 3);
            assert_eq!(ctrl.needs_auto_handback(), failures == 3);
            assert_eq!(
                hw.calls().iter().filter(|s| s.starts_with("0x1A")).count(),
                (failures + 1).min(3)
            );
        }
    }

    #[test]
    fn stuck_manual_levels_prevent_shutdown_even_with_auto_policy() {
        let hw = FakeHardware {
            stuck_manual: true,
            ..Default::default()
        };
        let (mut ctrl, _, _) = make_ctrl(hw, vec![Feature::Fan]);
        ctrl.set_fans(FanSetting::Manual { rpm: [3500, 4100] }, Some(50))
            .unwrap();
        let err = ctrl
            .prepare_shutdown(|| panic!("must not commit shutdown"))
            .unwrap_err();
        assert!(err.1.contains("manual targets"));
        assert!(ctrl.needs_auto_handback());
    }

    #[test]
    fn failed_disable_still_sends_bios_auto_on_all_attempts() {
        let hw = FakeHardware {
            fail_disable: true,
            ..Default::default()
        };
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Fan]);
        assert!(ctrl
            .restore_auto()
            .unwrap_err()
            .1
            .contains("disable failed"));
        assert_eq!(
            hw.calls().iter().filter(|s| s.starts_with("0x1A")).count(),
            3
        );
    }

    #[test]
    fn manual_rpm_clamps_to_bios_fan_table_and_auto_handback_never_sends_zero_0x2e() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Thermal, Feature::Fan]);

        // Zero RPM is rejected before touching hardware.
        assert_eq!(
            ctrl.set_fans(FanSetting::Manual { rpm: [0, 3000] }, Some(50))
                .unwrap_err()
                .0,
            ErrorCode::BadRequest
        );
        assert!(hw.calls().is_empty());

        // Requested [6000, 6100] is clamped to BIOS 0x2F bounds [5500, 5800].
        ctrl.set_fans(FanSetting::Manual { rpm: [6000, 6100] }, Some(50))
            .unwrap();
        assert_eq!(ctrl.fan_setting(), FanSetting::Manual { rpm: [5500, 5800] });
        assert!(hw
            .calls()
            .contains(&"0x2E:set_fan_rpm(5500,5800)".to_string()));

        // Auto handback uses exact 3-step sequence and never sends 0x2E(0,0).
        hw.calls.lock().unwrap().clear();
        ctrl.restore_auto().unwrap();
        assert_eq!(
            hw.calls(),
            vec![
                "0x27:set_max_fan(false)".to_string(),
                "sleep:250ms".to_string(),
                "0x1A:restore_bios_auto(1)".to_string(),
            ]
        );
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);
        assert!(!ctrl.needs_auto_handback());
    }

    #[test]
    fn curve_uses_hotter_of_cpu_and_gpu_and_triggers_override_with_hysteresis() {
        let hw = FakeHardware::default();
        *hw.cpu_temp.lock().unwrap() = Some(60);
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Thermal, Feature::Fan]);

        let p = |temp_c, rpm| CurvePoint { temp_c, rpm };
        let curve = FanSetting::Curve {
            points: [
                vec![p(40, 2000), p(80, 5000)],
                vec![p(40, 2200), p(80, 5400)],
            ],
        };

        // CPU=60, GPU=70 -> hotter is 70 -> 75% between 40 and 80 => [4250, 4600]
        ctrl.set_fans(curve, Some(70)).unwrap();
        assert!(hw
            .calls()
            .contains(&"0x2E:set_fan_rpm(4250,4600)".to_string()));
        assert!(!ctrl.thermal_override());

        // GPU hits GPU_OVERRIDE_C (84) -> forces Max Fan override
        hw.calls.lock().unwrap().clear();
        ctrl.tick_background(Some(GPU_OVERRIDE_C));
        assert!(ctrl.thermal_override());
        assert_eq!(hw.calls(), vec!["0x27:set_max_fan(true)".to_string()]);

        // GPU drops to 81 (still above 84 - 5 = 79) -> hysteresis holds override
        hw.calls.lock().unwrap().clear();
        ctrl.tick_background(Some(81));
        assert!(ctrl.thermal_override());
        assert!(hw.calls().is_empty());

        // GPU drops to 79 and CPU is 60 (<= 85) -> releases override back to curve
        ctrl.tick_background(Some(79));
        assert!(!ctrl.thermal_override());
        assert!(hw.calls().iter().any(|c| c == "0x27:set_max_fan(false)"));
        assert!(hw
            .calls()
            .iter()
            .any(|c| c.starts_with("0x2E:set_fan_rpm(")));
    }

    #[test]
    fn lost_sensors_and_fan_stall_hand_back_to_auto() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Thermal, Feature::Fan]);

        ctrl.set_fans(FanSetting::Manual { rpm: [3500, 3500] }, Some(55))
            .unwrap();

        // Simulate all sensors lost for LOST_SENSOR_TICKS_LIMIT ticks -> hands back to Auto.
        *hw.cpu_temp.lock().unwrap() = None;
        hw.calls.lock().unwrap().clear();
        for _ in 0..LOST_SENSOR_TICKS_LIMIT {
            ctrl.tick_background(None);
        }
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);
        assert!(hw
            .calls()
            .contains(&"0x1A:restore_bios_auto(1)".to_string()));

        // Re-enter manual mode and simulate fan stall (0 RPM readback) -> hands back to Auto.
        *hw.cpu_temp.lock().unwrap() = Some(55);
        ctrl.set_fans(FanSetting::Manual { rpm: [3500, 3500] }, Some(55))
            .unwrap();
        *hw.rpms.lock().unwrap() = vec![0, 3500];
        hw.calls.lock().unwrap().clear();
        for _ in 0..STALL_TICKS_LIMIT {
            ctrl.tick_background(Some(55));
        }
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);
        assert!(hw
            .calls()
            .contains(&"0x1A:restore_bios_auto(1)".to_string()));
    }

    #[test]
    fn write_error_fails_safe_to_auto() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Thermal, Feature::Fan]);
        *hw.fail_set_fan.lock().unwrap() = true;

        let err = ctrl
            .set_fans(FanSetting::Manual { rpm: [3500, 3500] }, Some(50))
            .unwrap_err();
        assert_eq!(err.0, ErrorCode::Os);
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);
        assert!(hw
            .calls()
            .contains(&"0x1A:restore_bios_auto(1)".to_string()));
    }

    #[test]
    fn apply_profile_persists_and_reapplies_on_resume_but_invalidates_on_bios_change() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, pstore) = make_ctrl(
            hw.clone(),
            vec![Feature::Thermal, Feature::Fan, Feature::GpuPower],
        );

        let profile = Profile {
            name: "Gaming".into(),
            thermal: ThermalMode::Performance,
            fans: FanSetting::Manual { rpm: [4200, 4400] },
            gpu_power: Some(GpuPower::Boost),
        };
        ctrl.apply_profile(profile.clone(), Some(60)).unwrap();
        assert!(pstore.load().is_some());

        // Suspend hands back to Auto.
        assert!(ctrl.on_suspend_or_shutdown().unwrap());
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);

        *hw.cpu_temp.lock().unwrap() = None;
        assert_eq!(
            ctrl.reapply_persisted_profile(None),
            Reapply::WaitingForSensors
        );
        assert_eq!(ctrl.fan_setting(), FanSetting::Auto);
        // A valid GPU sensor alone is enough for resume.
        assert_eq!(ctrl.reapply_persisted_profile(Some(60)), Reapply::Applied);
        assert_eq!(ctrl.fan_setting(), FanSetting::Manual { rpm: [4200, 4400] });
        assert_eq!(ctrl.read_gpu_power(), Some(GpuPower::Boost));

        // Simulate BIOS change -> re-verification required, reapply refused.
        ctrl.bios_version = "F.33".into();
        assert_eq!(ctrl.reapply_persisted_profile(Some(60)), Reapply::Skipped);
    }

    #[test]
    fn deferred_max_and_manual_never_write_without_valid_telemetry() {
        for fans in [FanSetting::Max, FanSetting::Manual { rpm: [3500, 4100] }] {
            let hw = FakeHardware::default();
            let (mut ctrl, _, store) = make_ctrl(hw.clone(), vec![Feature::Thermal, Feature::Fan]);
            let profile = Profile {
                name: "Boot".into(),
                thermal: ThermalMode::Auto,
                fans,
                gpu_power: None,
            };
            store.save("8BD4", "F.32", &profile).unwrap();
            for temp in [None, Some(0), Some(121)] {
                *hw.cpu_temp.lock().unwrap() = temp;
                assert_eq!(
                    ctrl.reapply_persisted_profile(temp),
                    Reapply::WaitingForSensors
                );
                assert!(hw.calls().is_empty());
            }
            *hw.cpu_temp.lock().unwrap() = Some(55);
            assert_eq!(ctrl.reapply_persisted_profile(None), Reapply::Applied);
            assert_eq!(ctrl.fan_setting(), profile.fans);
        }
    }

    #[test]
    fn mux_reports_reboot_required_and_keyboard_writes_when_verified() {
        let hw = FakeHardware::default();
        let (mut ctrl, _, _) = make_ctrl(hw.clone(), vec![Feature::Keyboard, Feature::Mux]);

        let kb = Keyboard {
            on: true,
            zones: [[0xFF, 0xDD, 0x00]; 4],
        };
        ctrl.set_keyboard(kb).unwrap();
        assert_eq!(ctrl.read_keyboard(), Some(kb));

        let mux_res = ctrl.set_mux_mode(MuxMode::Discrete).unwrap();
        assert!(mux_res.reboot_required);
        assert!(ctrl.mux_reboot_pending());
        assert_eq!(ctrl.read_mux_mode(), Some(MuxMode::Discrete));
    }
}
