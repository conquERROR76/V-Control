//! Persisted UI settings, built-in and custom profiles, and safe JSON storage.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vcontrol_core::control::{CurvePoint, FanSetting, GpuPower, Profile};
use vcontrol_core::protocol::ThermalMode;

use crate::i18n::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrayMode {
    #[default]
    SingleLogo,
    TwoFans,
    TwoTemps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KeyboardType {
    #[default]
    FourZoneRgb,
    SingleZoneRgb,
    SingleWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OmenKeyAction {
    #[default]
    ToggleWindow,
    CycleProfile,
    LaunchCustom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrayTempDisplay {
    #[default]
    Off,
    Cpu,
    Gpu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub lab: crate::lab::Config,
    pub lang: Lang,
    pub tray_mode: TrayMode,
    /// Visual fan index (0 = Left, 1 = Right) assigned to tray icon slot 1.
    pub tray_slot1_fan: usize,
    /// Visual fan index (0 = Left, 1 = Right) assigned to tray icon slot 2.
    pub tray_slot2_fan: usize,
    /// Optional temperature readout in a tray icon.
    pub tray_temp_display: TrayTempDisplay,
    /// Swaps physical fan 0/1 mapping to visual Left/Right across UI and tray.
    pub swap_fans: bool,
    /// User-selected keyboard backlight hardware type (4-zone RGB, single-zone RGB, or single white).
    pub keyboard_type: KeyboardType,
    /// Action triggered when the hardware OMEN key is pressed.
    pub omen_key_action: OmenKeyAction,
    /// Custom executable path, file, or URL launched when `omen_key_action == LaunchCustom`.
    pub omen_key_target: String,
    /// Non-intrusive GitHub Releases check on startup (never downloads/installs).
    pub check_updates_on_start: bool,
    #[serde(default)]
    pub first_close_notice_shown: bool,
    /// Legacy field kept for round trips. WM_CLOSE always hides the window.
    pub minimize_to_tray_on_close: bool,
    /// Passed to per-user Windows Run entry (`--minimized`).
    pub start_minimized: bool,
    /// A later explicit opt-out takes precedence over a retained shutdown snapshot.
    pub autostart_opt_out: bool,
    /// Auto-switch profile when AC / battery power changes.
    pub auto_switch_power: bool,
    pub ac_profile_name: String,
    pub battery_profile_name: String,
    /// User-defined profiles persisted locally.
    pub custom_profiles: Vec<Profile>,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            lab: Default::default(),
            lang: Lang::Tr,
            tray_mode: TrayMode::SingleLogo,
            tray_slot1_fan: 0,
            tray_slot2_fan: 1,
            tray_temp_display: TrayTempDisplay::Off,
            swap_fans: false,
            keyboard_type: KeyboardType::FourZoneRgb,
            omen_key_action: OmenKeyAction::ToggleWindow,
            omen_key_target: String::new(),
            check_updates_on_start: true,
            first_close_notice_shown: false,
            minimize_to_tray_on_close: true,
            start_minimized: true,
            autostart_opt_out: false,
            auto_switch_power: false,
            ac_profile_name: "Performance".to_string(),
            battery_profile_name: "Quiet".to_string(),
            custom_profiles: Vec::new(),
        }
    }
}

impl UiSettings {
    pub fn should_restore_autostart(&self, saved: Option<bool>, registered: bool) -> bool {
        saved == Some(true) && !registered && !self.autostart_opt_out
    }

    pub fn sanitize(&mut self) {
        self.tray_slot1_fan = self.tray_slot1_fan.min(1);
        self.tray_slot2_fan = self.tray_slot2_fan.min(1);
        self.omen_key_target = self.omen_key_target.trim().chars().take(512).collect();
        // Filter out any malformed custom profiles
        self.custom_profiles
            .retain(|p| !p.name.trim().is_empty() && p.fans.validate().is_ok());
    }

    pub fn load() -> Self {
        let Some(path) = settings_file_path() else {
            return Self::default();
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return Self::default();
        };
        match serde_json::from_slice::<UiSettings>(&bytes) {
            Ok(mut s) => {
                s.sanitize();
                s
            }
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = settings_file_path() else {
            return Err("APPDATA path unavailable".into());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &json).is_ok() {
            if std::fs::rename(&tmp, &path).is_ok() {
                return Ok(());
            }
            let _ = std::fs::remove_file(&tmp);
        }
        std::fs::write(&path, json).map_err(|e| e.to_string())
    }
}

pub fn settings_file_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("V-Control")
            .join("ui-settings.json")
    })
}

pub fn default_quiet_curve() -> Vec<CurvePoint> {
    vec![
        CurvePoint {
            temp_c: 45,
            rpm: 2000,
        },
        CurvePoint {
            temp_c: 60,
            rpm: 2400,
        },
        CurvePoint {
            temp_c: 75,
            rpm: 3200,
        },
        CurvePoint {
            temp_c: 85,
            rpm: 4400,
        },
    ]
}

pub fn default_balanced_curve() -> Vec<CurvePoint> {
    vec![
        CurvePoint {
            temp_c: 45,
            rpm: 2200,
        },
        CurvePoint {
            temp_c: 60,
            rpm: 3000,
        },
        CurvePoint {
            temp_c: 75,
            rpm: 4000,
        },
        CurvePoint {
            temp_c: 85,
            rpm: 5000,
        },
    ]
}

pub fn default_performance_curve() -> Vec<CurvePoint> {
    vec![
        CurvePoint {
            temp_c: 45,
            rpm: 2600,
        },
        CurvePoint {
            temp_c: 60,
            rpm: 3600,
        },
        CurvePoint {
            temp_c: 75,
            rpm: 4800,
        },
        CurvePoint {
            temp_c: 85,
            rpm: 5800,
        },
    ]
}

/// Built-in profiles (Quiet, Balanced, Performance, Max).
pub fn builtin_profiles() -> Vec<Profile> {
    let q = default_quiet_curve();
    let p = default_performance_curve();
    vec![
        Profile {
            name: "Quiet".to_string(),
            thermal: ThermalMode::Auto,
            fans: FanSetting::Curve {
                points: [q.clone(), q],
            },
            gpu_power: Some(GpuPower::Base),
        },
        Profile {
            name: "Balanced".to_string(),
            thermal: ThermalMode::Auto,
            fans: FanSetting::Auto,
            gpu_power: Some(GpuPower::Extra),
        },
        Profile {
            name: "Performance".to_string(),
            thermal: ThermalMode::Performance,
            fans: FanSetting::Curve {
                points: [p.clone(), p],
            },
            gpu_power: Some(GpuPower::Boost),
        },
        Profile {
            name: "Max".to_string(),
            thermal: ThermalMode::Max,
            fans: FanSetting::Max,
            gpu_power: Some(GpuPower::Boost),
        },
    ]
}

pub fn is_builtin_profile(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "quiet" | "balanced" | "performance" | "max"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_are_valid() {
        let list = builtin_profiles();
        assert_eq!(list.len(), 4);
        for p in &list {
            assert!(p.fans.validate().is_ok(), "profile {} invalid", p.name);
        }
    }

    #[test]
    fn first_close_notice_is_opt_in_for_legacy_settings() {
        let mut settings: UiSettings =
            serde_json::from_str(r#"{"minimize_to_tray_on_close":false}"#).unwrap();
        assert!(!settings.first_close_notice_shown);
        settings.first_close_notice_shown = true;
        let json = serde_json::to_string(&settings).unwrap();
        let saved: UiSettings = serde_json::from_str(&json).unwrap();
        assert!(saved.first_close_notice_shown);
        assert!(!saved.minimize_to_tray_on_close);
    }

    #[test]
    fn retained_autostart_is_restored_only_until_an_explicit_opt_out() {
        let mut settings: UiSettings = serde_json::from_str("{}").unwrap();
        assert!(settings.should_restore_autostart(Some(true), false));
        assert!(!settings.should_restore_autostart(Some(true), true));
        assert!(!settings.should_restore_autostart(Some(false), false));
        assert!(!settings.should_restore_autostart(None, false));
        settings.autostart_opt_out = true;
        assert!(!settings.should_restore_autostart(Some(true), false));
    }

    #[test]
    fn settings_roundtrip_json() {
        let mut s = UiSettings {
            tray_mode: TrayMode::TwoFans,
            tray_slot1_fan: 1,
            tray_slot2_fan: 0,
            tray_temp_display: TrayTempDisplay::Cpu,
            swap_fans: true,
            auto_switch_power: true,
            ..Default::default()
        };
        s.custom_profiles.push(Profile {
            name: "Gece Modu".into(),
            thermal: ThermalMode::Auto,
            fans: FanSetting::Manual { rpm: [2400, 2400] },
            gpu_power: Some(GpuPower::Base),
        });
        let raw = serde_json::to_string(&s).unwrap();
        let parsed: UiSettings = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, s);
    }
}
