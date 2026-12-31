//! Pure UI state model, temperature history, fan curve editor model, profiles,
//! keyboard editor, RAM savings tracker, and view-model helpers.

use std::collections::{HashMap, VecDeque};
use vcontrol_core::catalog::{Advice, HpService, HP_SERVICES};
use vcontrol_core::control::{
    CurvePoint, FanSetting, Feature, GpuPower, Keyboard, MuxMode, Profile, MAX_MANUAL_RPM,
    MIN_MANUAL_RPM,
};
use vcontrol_core::protocol::{ServiceStatus, Status, ThermalMode};

use crate::i18n::{self, Lang};
use crate::settings::{builtin_profiles, default_balanced_curve, is_builtin_profile, UiSettings};
use crate::win_util::PowerSource;

pub const TEMP_HISTORY_CAP: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Status,
    Fans,
    Profiles,
    Keyboard,
    Gpu,
    UnbloatHp,
    Hall,
    Lab,
    Settings,
}

impl Page {
    #[cfg(test)]
    pub const ALL: [Page; 9] = [
        Page::Status,
        Page::Fans,
        Page::Profiles,
        Page::Keyboard,
        Page::Gpu,
        Page::UnbloatHp,
        Page::Hall,
        Page::Lab,
        Page::Settings,
    ];

    pub fn from_cli(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "status" | "durum" => Some(Self::Status),
            "fans" | "fan" | "fanlar" => Some(Self::Fans),
            "profiles" | "profile" | "profiller" => Some(Self::Profiles),
            "keyboard" | "kb" | "klavye" => Some(Self::Keyboard),
            "gpu" => Some(Self::Gpu),
            "unbloathp" | "unbloat" => Some(Self::UnbloatHp),
            "lab" => Some(Self::Lab),
            "hall" => Some(Self::Hall),
            "settings" | "ayarlar" => Some(Self::Settings),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FanModeTab {
    #[default]
    Auto,
    Max,
    Manual,
    Curve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderTarget {
    FanManual(usize), // visual fan index: 0 = Left, 1 = Right
    KeyboardR,
    KeyboardG,
    KeyboardB,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputTarget {
    FanRpm(usize), // visual fan index: 0 = Left, 1 = Right
    ProfileName,
    OmenKeyTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ModalState {
    #[default]
    None,
    ConfirmDisableRecommended,
    ConfirmMuxSwitch(MuxMode),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempSample {
    pub cpu_c: Option<u32>,
    pub gpu_c: Option<u32>,
    pub gpu_mhz: Option<u32>,
    pub gpu_w: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionState {
    Demo,
    Connecting,
    Connected,
    ServiceNotRunning(String),
    SecurityRejected(String),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastText {
    Key(ToastKey),
    Raw(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKey {
    ProbeCopied,
    ProbeClipboardFailed,
    ProbeOffline,
    ModeUpdated,
    FansUpdated,
    ProfileApplied,
    ProfileSaved,
    ProfileDeleted,
    KeyboardUpdated,
    GpuUpdated,
    MuxUpdated,
    ServiceDisabled,
    ServiceRestored,
    RecommendedDone,
    RollbackDone,
    StartupUpdated,
    StartupDemoNote,
    Busy,
    NothingToDisable,
    InvalidRpm,
    EnterProfileName,
}

impl ToastText {
    pub fn resolve(&self, lang: Lang) -> String {
        let s = i18n::strings(lang);
        match self {
            Self::Raw(msg) => msg.clone(),
            Self::Key(ToastKey::ProbeCopied) => s.toast_probe_copied.into(),
            Self::Key(ToastKey::ProbeClipboardFailed) => s.toast_probe_clipboard_failed.into(),
            Self::Key(ToastKey::ProbeOffline) => s.toast_probe_offline.into(),
            Self::Key(ToastKey::ModeUpdated) => s.toast_mode_updated.into(),
            Self::Key(ToastKey::FansUpdated) => s.toast_fans_updated.into(),
            Self::Key(ToastKey::ProfileApplied) => s.toast_profile_applied.into(),
            Self::Key(ToastKey::ProfileSaved) => s.toast_profile_saved.into(),
            Self::Key(ToastKey::ProfileDeleted) => s.toast_profile_deleted.into(),
            Self::Key(ToastKey::KeyboardUpdated) => s.toast_keyboard_updated.into(),
            Self::Key(ToastKey::GpuUpdated) => s.toast_gpu_updated.into(),
            Self::Key(ToastKey::MuxUpdated) => s.toast_mux_updated.into(),
            Self::Key(ToastKey::ServiceDisabled) => s.toast_service_disabled.into(),
            Self::Key(ToastKey::ServiceRestored) => s.toast_service_restored.into(),
            Self::Key(ToastKey::RecommendedDone) => s.toast_recommended_done.into(),
            Self::Key(ToastKey::RollbackDone) => s.toast_rollback_done.into(),
            Self::Key(ToastKey::StartupUpdated) => s.toast_startup_updated.into(),
            Self::Key(ToastKey::StartupDemoNote) => s.toast_startup_demo_note.into(),
            Self::Key(ToastKey::Busy) => s.toast_busy.into(),
            Self::Key(ToastKey::NothingToDisable) => s.modal_nothing_to_disable.into(),
            Self::Key(ToastKey::InvalidRpm) => s.toast_invalid_rpm.into(),
            Self::Key(ToastKey::EnterProfileName) => s.toast_enter_profile_name.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: ToastText,
}

#[derive(Debug, Clone)]
pub struct ServiceRowView {
    pub catalog: &'static HpService,
    pub live: Option<ServiceStatus>,
}

impl ServiceRowView {
    pub fn can_disable(&self, service_available: bool) -> bool {
        if !service_available {
            return false;
        }
        match &self.live {
            Some(s) => s.installed && s.verified && !s.disabled,
            None => false,
        }
    }

    pub fn can_restore(&self, service_available: bool) -> bool {
        if !service_available {
            return false;
        }
        match &self.live {
            Some(s) => s.installed && s.verified && s.disabled,
            None => false,
        }
    }
}

/// Tracks the last observed running RAM working set for each HP service.
#[derive(Debug, Default, Clone)]
pub struct RamSavingsTracker {
    baseline_bytes: HashMap<String, u64>,
}

impl RamSavingsTracker {
    pub fn record_status(&mut self, services: &[ServiceStatus]) {
        for svc in services {
            if svc.ram_bytes > 0 {
                self.baseline_bytes
                    .insert(svc.name.to_ascii_lowercase(), svc.ram_bytes);
            }
        }
    }

    pub fn saved_bytes(&self, services: &[ServiceStatus]) -> u64 {
        services
            .iter()
            .filter(|s| s.installed && s.disabled)
            .map(|s| {
                let baseline = self
                    .baseline_bytes
                    .get(&s.name.to_ascii_lowercase())
                    .copied()
                    .unwrap_or(0);
                baseline.saturating_sub(s.ram_bytes)
            })
            .sum()
    }

    pub fn active_bytes(services: &[ServiceStatus]) -> u64 {
        services.iter().map(|s| s.ram_bytes).sum()
    }
}

pub struct AppState {
    pub switches: [bool; 7],
    pub bios_changed: bool,
    pub hall: crate::hall::Diagnostics,
    pub demo_mode: bool,
    pub demo_override: bool,
    pub demo_locked: bool,
    pub settings: UiSettings,
    pub start_with_windows: bool,
    pub page: Page,
    pub connection: ConnectionState,
    pub status: Option<Status>,
    pub ram_tracker: RamSavingsTracker,
    pub temp_history: VecDeque<TempSample>,
    pub power_source: PowerSource,
    pub busy: bool,
    pub modal: ModalState,
    pub toast: Option<Toast>,
    pub offline_banner_dismissed: bool,
    pub scroll_y: f32,

    // Fan editor state (arrays are indexed by firmware fan index 0/1)
    pub fan_mode_tab: FanModeTab,
    pub manual_rpm: [u32; 2],
    pub fans_linked: bool,
    pub focused_fan: Option<usize>, // visual fan index (0=L, 1=R)
    pub curves: [Vec<CurvePoint>; 2],
    pub selected_curve_pt: [usize; 2],
    pub fans_synced: bool,

    // Profiles
    pub active_profile: Option<String>,
    pub profile_name_draft: String,

    // Keyboard editor state
    pub kb_draft: Keyboard,
    pub kb_selected_zone: Option<usize>, // None = All 4 zones, Some(0..4) = single zone
    pub kb_synced: bool,

    // Active drag & text input
    pub active_input: Option<TextInputTarget>,
    pub input_buf: String,
    pub process_ram_mb: f64,
    pub update_state: crate::update::UpdateState,
}

impl AppState {
    pub fn new(demo_mode: bool, settings: UiSettings, start_with_windows: bool) -> Self {
        let balanced = default_balanced_curve();
        let mut temp_history = VecDeque::with_capacity(TEMP_HISTORY_CAP);
        if demo_mode {
            // Seed a realistic 32-sample history so the Status graph is rich immediately.
            for i in 0..32u32 {
                let phase = i as f32 * 0.35;
                let cpu = (61.0 + phase.sin() * 5.0 + (i as f32 * 0.08)).round() as u32;
                let gpu =
                    (49.0 + (phase * 0.8 + 0.7).cos() * 4.0 + (i as f32 * 0.06)).round() as u32;
                temp_history.push_back(TempSample {
                    cpu_c: Some(cpu),
                    gpu_c: Some(gpu),gpu_mhz:None,gpu_w:None,
                });
            }
        }

        Self {
            switches: [false; 7],
            bios_changed: false,
            hall: Default::default(),
            demo_mode,
            demo_override: false,
            demo_locked: false,
            settings,
            start_with_windows,
            page: Page::Status,
            connection: if demo_mode {
                ConnectionState::Demo
            } else {
                ConnectionState::Connecting
            },
            status: None,
            ram_tracker: RamSavingsTracker::default(),
            temp_history,
            power_source: PowerSource::Unknown,
            busy: false,
            modal: ModalState::None,
            toast: None,
            offline_banner_dismissed: false,
            scroll_y: 0.0,
            fan_mode_tab: FanModeTab::Auto,
            manual_rpm: [3200, 3200],
            fans_linked: true,
            focused_fan: None,
            curves: [balanced.clone(), balanced],
            selected_curve_pt: [1, 1],
            fans_synced: false,
            active_profile: demo_mode.then(|| "Balanced".to_string()),
            profile_name_draft: String::new(),
            kb_draft: Keyboard {
                on: true,
                zones: [
                    [0xFF, 0xDD, 0x00],
                    [0xFF, 0xDD, 0x00],
                    [0xF5, 0xF5, 0xF7],
                    [0xFF, 0xDD, 0x00],
                ],
            },
            kb_selected_zone: None,
            kb_synced: false,
            active_input: None,
            input_buf: String::new(),
            process_ram_mb: 0.0,
            update_state: crate::update::UpdateState::Idle,
        }
    }

    pub fn lang(&self) -> Lang {
        self.settings.lang
    }

    /// A successful pipe connection alone does not verify the sensor feed.
    pub fn is_service_and_telemetry_ready(&self) -> bool {
        matches!(self.connection, ConnectionState::Connected)
            && self.status.as_ref().is_some_and(|s| {
                s.cpu_temp_c.unwrap_or(0) > 0 || s.gpu_temp_c.unwrap_or(0) > 0
            })
    }

    pub fn service_available(&self) -> bool {
        matches!(
            self.connection,
            ConnectionState::Connected | ConnectionState::Demo
        ) && self.status.is_some()
    }

    pub fn update_status(&mut self, status: Status) {
        self.ram_tracker.record_status(&status.services);
        if status.cpu_temp_c.is_some() || status.gpu_temp_c.is_some() {
            if self.temp_history.len() >= TEMP_HISTORY_CAP {
                self.temp_history.pop_front();
            }
            self.temp_history.push_back(TempSample {
                cpu_c: status.cpu_temp_c,
                gpu_c: status.gpu_temp_c,gpu_mhz:status.gpu_mhz,gpu_w:status.gpu_power_w,
            });
        }

        if !self.fans_synced {
            self.sync_fans_from_status(&status);
            self.fans_synced = true;
        }
        if !self.kb_synced {
            if let Some(kb) = status.keyboard {
                self.kb_draft = kb;
                self.kb_synced = true;
            }
        }

        self.status = Some(status);
        if !self.demo_mode {
            self.connection = ConnectionState::Connected;
            self.offline_banner_dismissed = false;
        }
    }

    pub fn sync_fans_from_status(&mut self, status: &Status) {
        match &status.fans {
            FanSetting::Auto => {
                self.fan_mode_tab = FanModeTab::Auto;
            }
            FanSetting::Max => {
                self.fan_mode_tab = FanModeTab::Max;
            }
            FanSetting::Manual { rpm } => {
                self.fan_mode_tab = FanModeTab::Manual;
                self.manual_rpm = *rpm;
                self.fans_linked = rpm[0] == rpm[1];
            }
            FanSetting::Curve { points } => {
                self.fan_mode_tab = FanModeTab::Curve;
                if points[0].len() >= 2 {
                    self.curves[0] = points[0].clone();
                }
                if points[1].len() >= 2 {
                    self.curves[1] = points[1].clone();
                }
                self.selected_curve_pt[0] =
                    self.selected_curve_pt[0].min(self.curves[0].len().saturating_sub(1));
                self.selected_curve_pt[1] =
                    self.selected_curve_pt[1].min(self.curves[1].len().saturating_sub(1));
            }
        }
        if let (Some(&r0), Some(&r1)) = (status.fan_rpm.first(), status.fan_rpm.get(1)) {
            if !matches!(status.fans, FanSetting::Manual { .. }) {
                self.manual_rpm = [
                    r0.clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM),
                    r1.clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM),
                ];
            }
        }
    }

    /// True if `feature` is verified in `Status.features` right now.
    pub fn has_feature(&self, feature: Feature) -> bool {
        self.service_available()
            && self
                .status
                .as_ref()
                .is_some_and(|s| s.features.contains(&feature))
    }

    pub fn feature_writable(&self, feature: Feature) -> bool {
        self.has_feature(feature)
            && !self.busy
            && (self.demo_mode
                || !matches!(feature, Feature::Thermal | Feature::Fan)
                || self.is_service_and_telemetry_ready())
    }

    pub fn can_apply_profile(&self, p: &Profile) -> bool {
        self.feature_writable(Feature::Thermal)
            && (matches!(p.fans, FanSetting::Auto | FanSetting::Max)
                || self.has_feature(Feature::Fan))
            && (p.gpu_power.is_none() || self.has_feature(Feature::GpuPower))
    }

    pub fn thermal_override_active(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.thermal_override)
    }

    /// Maps visual fan index (`0` = Left under left hand, `1` = Right under right hand)
    /// to firmware fan index (`0` or `1`), combining board default seated orientation
    /// with the user's manual swap override.
    pub fn visual_to_hw_fan(&self, visual: usize) -> usize {
        let v = visual.min(1);
        let board_default_swap = self
            .status
            .as_ref()
            .and_then(|st| vcontrol_core::board::find(&st.board_id))
            .is_some_and(|b| b.default_swap_fans);
        if board_default_swap ^ self.settings.swap_fans {
            1 - v
        } else {
            v
        }
    }

    /// Returns live RPM for visual fan index (`0` = Left, `1` = Right).
    pub fn visual_fan_rpm(&self, visual: usize) -> Option<u32> {
        let hw = self.visual_to_hw_fan(visual);
        self.status.as_ref()?.fan_rpm.get(hw).copied()
    }

    pub fn manual_rpm_for_visual(&self, visual: usize) -> u32 {
        let hw = self.visual_to_hw_fan(visual);
        self.manual_rpm[hw]
    }

    pub fn set_manual_rpm_for_visual(&mut self, visual: usize, rpm: u32) {
        let clamped = rpm.clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM);
        let hw = self.visual_to_hw_fan(visual);
        self.manual_rpm[hw] = clamped;
        if self.fans_linked {
            self.manual_rpm[1 - hw] = clamped;
        }
    }

    pub fn curve_for_visual(&self, visual: usize) -> &[CurvePoint] {
        let hw = self.visual_to_hw_fan(visual);
        &self.curves[hw]
    }

    pub fn selected_curve_idx_for_visual(&self, visual: usize) -> usize {
        let hw = self.visual_to_hw_fan(visual);
        self.selected_curve_pt[hw].min(self.curves[hw].len().saturating_sub(1))
    }

    pub fn set_selected_curve_idx_for_visual(&mut self, visual: usize, idx: usize) {
        let hw = self.visual_to_hw_fan(visual);
        let max_idx = self.curves[hw].len().saturating_sub(1);
        self.selected_curve_pt[hw] = idx.min(max_idx);
    }

    /// Updates a curve point while strictly preserving `FanSetting::validate()` invariants
    /// (rising temp_c, non-falling rpm, within safe bounds).
    pub fn move_curve_point(&mut self, visual: usize, pt_idx: usize, temp_c: u32, rpm: u32) {
        let hw = self.visual_to_hw_fan(visual);
        apply_curve_point_move(&mut self.curves[hw], pt_idx, temp_c, rpm);
        if self.fans_linked {
            self.curves[1 - hw] = self.curves[hw].clone();
            self.selected_curve_pt[1 - hw] =
                pt_idx.min(self.curves[1 - hw].len().saturating_sub(1));
        }
    }

    pub fn add_curve_point(&mut self, visual: usize) {
        let hw = self.visual_to_hw_fan(visual);
        if self.curves[hw].len() >= 10 {
            return;
        }
        // Find widest temperature gap and insert midpoint
        let mut best_gap = 0u32;
        let mut best_idx = 0usize;
        for (i, w) in self.curves[hw].windows(2).enumerate() {
            let gap = w[1].temp_c.saturating_sub(w[0].temp_c);
            if gap > best_gap {
                best_gap = gap;
                best_idx = i;
            }
        }
        if best_gap < 2 {
            return;
        }
        let a = self.curves[hw][best_idx];
        let b = self.curves[hw][best_idx + 1];
        let mid_temp = (a.temp_c + b.temp_c) / 2;
        let mid_rpm = (((a.rpm + b.rpm) / 2) / 100 * 100).clamp(a.rpm, b.rpm);
        self.curves[hw].insert(
            best_idx + 1,
            CurvePoint {
                temp_c: mid_temp,
                rpm: mid_rpm,
            },
        );
        self.selected_curve_pt[hw] = best_idx + 1;
        if self.fans_linked {
            self.curves[1 - hw] = self.curves[hw].clone();
            self.selected_curve_pt[1 - hw] = best_idx + 1;
        }
    }

    pub fn remove_curve_point(&mut self, visual: usize) {
        let hw = self.visual_to_hw_fan(visual);
        if self.curves[hw].len() <= 2 {
            return;
        }
        let idx = self.selected_curve_pt[hw].min(self.curves[hw].len() - 1);
        self.curves[hw].remove(idx);
        self.selected_curve_pt[hw] = idx.min(self.curves[hw].len() - 1);
        if self.fans_linked {
            self.curves[1 - hw] = self.curves[hw].clone();
            self.selected_curve_pt[1 - hw] = self.selected_curve_pt[hw];
        }
    }

    pub fn reset_curve(&mut self, visual: usize) {
        let hw = self.visual_to_hw_fan(visual);
        self.curves[hw] = default_balanced_curve();
        self.selected_curve_pt[hw] = 1;
        if self.fans_linked {
            self.curves[1 - hw] = self.curves[hw].clone();
            self.selected_curve_pt[1 - hw] = 1;
        }
    }

    pub fn build_current_fan_setting(&self) -> FanSetting {
        match self.fan_mode_tab {
            FanModeTab::Auto => FanSetting::Auto,
            FanModeTab::Max => FanSetting::Max,
            FanModeTab::Manual => FanSetting::Manual {
                rpm: self.manual_rpm,
            },
            FanModeTab::Curve => FanSetting::Curve {
                points: self.curves.clone(),
            },
        }
    }

    pub fn all_profiles(&self) -> Vec<Profile> {
        let mut list = builtin_profiles();
        list.extend(self.settings.custom_profiles.iter().cloned());
        list
    }

    pub fn find_profile(&self, name: &str) -> Option<Profile> {
        self.all_profiles()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn save_current_as_profile(&mut self, raw_name: &str) -> Result<String, ToastKey> {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err(ToastKey::EnterProfileName);
        }
        let clean_name: String = name.chars().take(28).collect();
        let thermal = self.current_mode().unwrap_or(ThermalMode::Auto);
        let fans = self.build_current_fan_setting();
        let gpu_power = self.status.as_ref().and_then(|s| s.gpu_power_level);
        let profile = Profile {
            name: clean_name.clone(),
            thermal,
            fans,
            gpu_power,
        };
        if let Some(existing) = self
            .settings
            .custom_profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&clean_name))
        {
            *existing = profile;
        } else {
            self.settings.custom_profiles.push(profile);
        }
        if self.active_profile.as_deref() == Some(&clean_name) {
            self.active_profile = None;
        }
        self.profile_name_draft.clear();
        Ok(clean_name)
    }

    pub fn delete_custom_profile(&mut self, name: &str) -> bool {
        if is_builtin_profile(name) {
            return false;
        }
        let before = self.settings.custom_profiles.len();
        self.settings
            .custom_profiles
            .retain(|p| !p.name.eq_ignore_ascii_case(name));
        self.settings.custom_profiles.len() < before
    }

    /// Active RGB triple for the currently selected keyboard zone (or zone 0 when All selected).
    pub fn kb_active_rgb(&self) -> [u8; 3] {
        let idx = self.kb_selected_zone.unwrap_or(0).min(3);
        self.kb_draft.zones[idx]
    }

    pub fn kb_set_channel(&mut self, channel: usize, val: u8) {
        match self.kb_selected_zone {
            None => {
                for z in &mut self.kb_draft.zones {
                    z[channel] = val;
                }
            }
            Some(idx) if idx < 4 => {
                self.kb_draft.zones[idx][channel] = val;
            }
            _ => {}
        }
    }

    pub fn kb_set_color(&mut self, rgb: [u8; 3]) {
        match self.kb_selected_zone {
            None => {
                self.kb_draft.zones = [rgb; 4];
            }
            Some(idx) if idx < 4 => {
                self.kb_draft.zones[idx] = rgb;
            }
            _ => {}
        }
    }

    pub fn service_rows(&self) -> Vec<ServiceRowView> {
        let live_slice: &[ServiceStatus] = self
            .status
            .as_ref()
            .map(|s| s.services.as_slice())
            .unwrap_or(&[]);

        HP_SERVICES
            .iter()
            .map(|catalog| {
                let live = live_slice
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(catalog.name))
                    .cloned();
                ServiceRowView { catalog, live }
            })
            .collect()
    }

    pub fn recommended_targets(&self) -> Vec<String> {
        if !self.service_available() {
            return Vec::new();
        }
        self.service_rows()
            .into_iter()
            .filter(|row| row.catalog.advice == Advice::Disable && row.can_disable(true))
            .map(|row| row.catalog.name.to_string())
            .collect()
    }

    pub fn can_rollback_all(&self) -> bool {
        self.service_available()
            && !self.busy
            && self.status.as_ref().is_some_and(|s| s.has_snapshot)
    }

    pub fn saved_ram_mb(&self) -> f64 {
        let bytes = self
            .status
            .as_ref()
            .map(|s| self.ram_tracker.saved_bytes(&s.services))
            .unwrap_or(0);
        bytes_to_mb(bytes)
    }

    pub fn active_ram_mb(&self) -> f64 {
        let bytes = self
            .status
            .as_ref()
            .map(|s| RamSavingsTracker::active_bytes(&s.services))
            .unwrap_or(0);
        bytes_to_mb(bytes)
    }

    pub fn current_mode(&self) -> Option<ThermalMode> {
        self.status.as_ref().and_then(|s| s.mode)
    }

    pub fn current_gpu_power(&self) -> Option<GpuPower> {
        self.status.as_ref().and_then(|s| s.gpu_power_level)
    }

    pub fn current_mux(&self) -> Option<MuxMode> {
        self.status.as_ref().and_then(|s| s.mux)
    }

    pub fn hot_temp_c(&self) -> Option<u32> {
        let s = self.status.as_ref()?;
        match (s.cpu_temp_c, s.gpu_temp_c) {
            (Some(c), Some(g)) => Some(c.max(g)),
            (Some(c), None) => Some(c),
            (None, Some(g)) => Some(g),
            (None, None) => None,
        }
    }

    pub fn format_cpu_temp(&self) -> String {
        match self.status.as_ref().and_then(|s| s.cpu_temp_c) {
            Some(t) => format!("{t} °C"),
            None => "—".to_string(),
        }
    }

    pub fn format_gpu_temp(&self) -> String {
        match self.status.as_ref().and_then(|s| s.gpu_temp_c) {
            Some(t) => format!("{t} °C"),
            None => "—".to_string(),
        }
    }

    pub fn format_gpu_power(&self) -> String {
        match self.status.as_ref().and_then(|s| s.gpu_power_w) {
            Some(w) => format!("{w:.1} W"),
            None => "—".to_string(),
        }
    }

    pub fn format_fan_visual(&self, visual: usize) -> String {
        match self.visual_fan_rpm(visual) {
            Some(r) => format!("{r} RPM"),
            None => "—".to_string(),
        }
    }

    pub fn set_toast_key(&mut self, kind: ToastKind, key: ToastKey) {
        self.toast = Some(Toast {
            kind,
            text: ToastText::Key(key),
        });
    }

    pub fn set_toast_raw(&mut self, kind: ToastKind, message: impl Into<String>) {
        self.toast = Some(Toast {
            kind,
            text: ToastText::Raw(message.into()),
        });
    }
}

fn apply_curve_point_move(curve: &mut [CurvePoint], idx: usize, temp_c: u32, rpm: u32) {
    if idx >= curve.len() {
        return;
    }
    let min_temp = if idx == 0 {
        30
    } else {
        curve[idx - 1].temp_c + 2
    };
    let max_temp = if idx + 1 >= curve.len() {
        100
    } else {
        curve[idx + 1].temp_c.saturating_sub(2)
    };
    let min_rpm = if idx == 0 {
        MIN_MANUAL_RPM
    } else {
        curve[idx - 1].rpm
    };
    let max_rpm = if idx + 1 >= curve.len() {
        MAX_MANUAL_RPM
    } else {
        curve[idx + 1].rpm
    };

    let snapped_rpm = ((rpm + 50) / 100 * 100).clamp(min_rpm, max_rpm);
    curve[idx] = CurvePoint {
        temp_c: temp_c.clamp(min_temp, max_temp.max(min_temp)),
        rpm: snapped_rpm,
    };
}

pub fn bytes_to_mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

pub fn build_report_issue_url(board_id: Option<&str>, bios: Option<&str>, lang: Lang) -> String {
    let board = board_id.filter(|s| !s.is_empty()).unwrap_or("Unknown");
    let bios_v = bios.filter(|s| !s.is_empty()).unwrap_or("Unknown");
    let title = format!("Board Support: {board} (BIOS {bios_v})");
    let body = match lang {
        Lang::Tr => format!(
            "Anakart: `{board}`\nBIOS: `{bios_v}`\n\n### Probe JSON\nPanoya kopyalanan JSON raporunu aşağıya yapıştırın (`Ctrl+V`):\n\n```json\n\n```"
        ),
        Lang::En => format!(
            "Board: `{board}`\nBIOS: `{bios_v}`\n\n### Probe JSON\nPaste the probe JSON copied to your clipboard below (`Ctrl+V`):\n\n```json\n\n```"
        ),
        _ => format!(
            "{}: {board} (BIOS {bios_v})\n\n{} (Ctrl+V)",
            i18n::strings(lang).board_label,
            lang.pick([
                "",
                "",
                "JSON-Bericht einfügen",
                "Вставьте отчёт JSON",
                "ألصق تقرير JSON",
                "Prilepite poročilo JSON",
                "Pega el informe JSON",
                "粘贴 JSON 报告",
                "Cole o relatório JSON",
                "Cole o relatório JSON",
                "Collez le rapport JSON",
                "JSON रिपोर्ट पेस्ट करें",
            ])
        ),
    };
    format!(
        "{}/new?title={}&body={}",
        i18n::URL_GITHUB_ISSUES,
        percent_encode(&title),
        percent_encode(&body)
    )
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::DemoBackend;

    #[test]
    fn recommended_targets_only_includes_advice_disable() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        let demo = DemoBackend::new();
        state.update_status(demo.status());
        let targets = state.recommended_targets();
        assert_eq!(targets, vec!["HpTouchpointAnalyticsService", "HPDiagsCap"]);
        assert!(!targets.iter().any(|t| t == "HPOmenCap"));
    }

    #[test]
    fn feature_gating_respects_status_features() {
        let mut state = AppState::new(false, UiSettings::default(), false);
        let mut status = DemoBackend::new().status();
        status.features = vec![Feature::Thermal, Feature::Fan];
        state.update_status(status);

        assert!(state.has_feature(Feature::Thermal));
        assert!(state.has_feature(Feature::Fan));
        assert!(!state.has_feature(Feature::GpuPower));
        assert!(!state.has_feature(Feature::Keyboard));
        assert!(!state.has_feature(Feature::Mux));
    }

    #[test]
    fn swap_fans_and_link_work_correctly() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        let mut st = DemoBackend::new().status();
        st.fan_rpm = vec![2500, 4100];
        state.update_status(st);

        assert_eq!(state.visual_fan_rpm(0), Some(2500));
        assert_eq!(state.visual_fan_rpm(1), Some(4100));

        state.settings.swap_fans = true;
        assert_eq!(state.visual_fan_rpm(0), Some(4100));
        assert_eq!(state.visual_fan_rpm(1), Some(2500));

        state.fans_linked = false;
        state.set_manual_rpm_for_visual(0, 3300); // visual 0 -> hw 1 when swapped
        assert_eq!(state.manual_rpm[1], 3300);
        assert_ne!(state.manual_rpm[0], 3300);

        state.fans_linked = true;
        state.set_manual_rpm_for_visual(0, 4500);
        assert_eq!(state.manual_rpm, [4500, 4500]);
    }

    #[test]
    fn curve_editing_preserves_invariants() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        state.move_curve_point(0, 1, 95, 6000); // tries to exceed next point
        let setting = FanSetting::Curve {
            points: state.curves.clone(),
        };
        assert!(setting.validate().is_ok());

        state.add_curve_point(0);
        let setting2 = FanSetting::Curve {
            points: state.curves.clone(),
        };
        assert!(setting2.validate().is_ok());
        assert_eq!(state.curves[0].len(), 5);

        state.remove_curve_point(0);
        assert_eq!(state.curves[0].len(), 4);
    }

    #[test]
    fn fan_control_requires_connected_live_telemetry() {
        let mut state = AppState::new(false, Default::default(), false);
        assert!(!state.is_service_and_telemetry_ready());
        let mut st = DemoBackend::new().status();
        st.cpu_temp_c = None;
        st.gpu_temp_c = None;
        state.update_status(st.clone());
        assert!(!state.is_service_and_telemetry_ready());
        st.cpu_temp_c = Some(0);
        st.gpu_temp_c = Some(0);
        state.update_status(st.clone());
        assert!(!state.is_service_and_telemetry_ready());
        assert!(!state.feature_writable(Feature::Fan));
        assert!(!state.can_apply_profile(&state.find_profile("Balanced").unwrap()));
        st.gpu_temp_c = Some(43);
        state.update_status(st.clone());
        assert!(state.is_service_and_telemetry_ready());
        st.cpu_temp_c = Some(52);
        st.gpu_temp_c = None;
        state.update_status(st);
        assert!(state.is_service_and_telemetry_ready());
        state.connection = ConnectionState::Error("offline".into());
        assert!(!state.is_service_and_telemetry_ready());
    }

    #[test]
    fn profiles_require_every_requested_feature() {
        let mut state = AppState::new(false, Default::default(), false);
        assert!(state.active_profile.is_none());
        let mut st = DemoBackend::new().status();
        st.features = vec![Feature::Thermal];
        state.update_status(st);
        let mut p = state.find_profile("Balanced").unwrap();
        assert!(!state.can_apply_profile(&p));
        p.gpu_power = None;
        assert!(state.can_apply_profile(&p));
        p.fans = FanSetting::Manual { rpm: [3000, 4000] };
        assert!(!state.can_apply_profile(&p));
    }
    #[test]
    fn custom_profile_save_and_delete() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        state.update_status(DemoBackend::new().status());
        let saved = state.save_current_as_profile("Gece Modu");
        assert_eq!(saved, Ok("Gece Modu".to_string()));
        assert!(state.find_profile("Gece Modu").is_some());
        assert!(!state.delete_custom_profile("Quiet"));
        assert!(state.delete_custom_profile("Gece Modu"));
        assert!(state.find_profile("Gece Modu").is_none());
    }
}
