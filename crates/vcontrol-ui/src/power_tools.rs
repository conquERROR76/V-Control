//! Power, battery, GPU process, click-through HUD overlay, display/CPU automation,
//! and crash-safe temporary lid-close protection tools for V-Control UI.
//!
//! Action IDs:
//! - `0`: Battery & AC adapter health/wattage/drain/HP ABO report popup
//! - `1`: On-demand RTX GPU process inspector popup (never polled in background)
//! - `2`: Click-through game overlay toggle (no DLL injection, no fabricated FPS)
//! - `3`: Battery 60 Hz / AC max Hz refresh rate automation toggle (pauses during Hall tests)
//! - `4`: CPU Turbo Boost automation toggle (pauses during Hall tests)
//! - `5`: Temporary AC-only lid-close protection toggle (explicit confirm, warning, timeout,
//!   verified battery/exit/crash rollback BEFORE modifying any lid setting)

mod automation;
mod battery;
mod gpu_procs;
mod l10n;
mod lid_guard;
mod overlay;
mod webcam_mirror;

use crate::state::AppState;
use crate::win_util::{self, PowerSource};

#[derive(Default)]
pub struct Tools {
    battery: battery::BatteryTracker,
    overlay: overlay::OverlayController,
    auto: automation::AutomationState,
    lid: lid_guard::LidGuard,
    webcam: webcam_mirror::WebcamMirror,
}

impl Drop for Tools {
    fn drop(&mut self) {
        self.restore_power();
        self.restore_camera();
    }
}

impl Tools {
    /// Periodic update invoked every ~2-3 seconds by the host UI loop.
    pub fn tick(&mut self, state: &AppState) {
        let power = effective_power_source(state);
        self.battery.tick(state.demo_mode, power, state.lang());
        self.auto.tick(state, power);
        self.lid.tick(state, power);
        self.overlay
            .update(state, &self.battery.last, self.battery.ac_drain_warning);
    }

    /// Executes a user-initiated tool action or toggles a feature.
    pub fn action(&mut self, id: usize, state: &AppState) {
        let power = effective_power_source(state);
        match id {
            0 => self
                .battery
                .show_report(state.demo_mode, power, state.lang()),
            1 => gpu_procs::show_report(state.demo_mode, state.lang()),
            2 => self
                .overlay
                .toggle(state, &self.battery.last, self.battery.ac_drain_warning),
            3 => self.auto.toggle_hz(state),
            4 => self.auto.toggle_cpu_boost(state),
            5 => {
                // Enforce live AC check before arming temporary lid protection
                if !self.lid.is_enabled() && !state.demo_mode && !matches!(power, PowerSource::Ac) {
                    let lang = state.lang();
                    lid_guard::LidBackend::show_notice(
                        &lid_guard::WinLidBackend,
                        l10n::lid_title(lang),
                        l10n::lid_ac_only_error(lang),
                        true,
                    );
                    return;
                }
                self.lid.toggle(state);
            }
            6 => self.webcam.toggle(state),
            _ => {}
        }
    }

    pub fn restore_power(&mut self) {
        self.overlay.stop();
        self.lid.restore_and_disarm();
        self.auto.restore_all();
    }

    pub fn restore_camera(&mut self) {
        self.webcam.restore_silent();
    }

    /// Restores temporary OS overrides immediately (called on Windows session shutdown).
    pub fn restore_on_shutdown(&mut self) {
        self.restore_power();
        self.restore_camera();
    }

    /// Returns whether toggleable feature `id` is currently enabled.
    pub fn enabled(&self, id: usize) -> bool {
        match id {
            2 => self.overlay.is_enabled(),
            3 => self.auto.hz_enabled(),
            4 => self.auto.boost_enabled(),
            5 => self.lid.is_enabled(),
            6 => self.webcam.is_enabled(),
            _ => false,
        }
    }
}

fn effective_power_source(state: &AppState) -> PowerSource {
    if state.demo_mode {
        return state.power_source;
    }
    match win_util::query_power_source() {
        PowerSource::Unknown => state.power_source,
        live => live,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::UiSettings;

    #[test]
    fn default_tools_starts_disabled_and_api_works_in_demo_mode() {
        let mut tools = Tools::default();
        for id in 0..=6 {
            assert!(!tools.enabled(id));
        }

        let mut st = AppState::new(true, UiSettings::default(), false);
        st.power_source = PowerSource::Ac;

        // Tick works safely in demo mode without modifying system settings
        tools.tick(&st);

        // Toggle Hz (3) and CPU boost (4) in demo mode
        tools.action(3, &st);
        assert!(tools.enabled(3));
        tools.action(4, &st);
        assert!(tools.enabled(4));

        // Unknown action ID is a safe no-op
        tools.action(99, &st);
        assert!(!tools.enabled(99));

        // Toggle off cleanly
        tools.action(3, &st);
        tools.action(4, &st);
        assert!(!tools.enabled(3));
        assert!(!tools.enabled(4));
    }
}
