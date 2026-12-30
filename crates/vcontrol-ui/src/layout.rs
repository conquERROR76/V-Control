//! Pure DIP layout and hit-testing engine for all 8 pages, interactive sliders,
//! draggable fan curve graphs, text inputs, modals, and live tray previews.

use vcontrol_core::control::{Feature, GpuPower, MuxMode, MAX_MANUAL_RPM, MIN_MANUAL_RPM};
use vcontrol_core::protocol::ThermalMode;

use crate::i18n::{self, Lang};
use crate::settings::{is_builtin_profile, KeyboardType, OmenKeyAction, TrayMode, TrayTempDisplay};
use crate::state::{
    AppState, ConnectionState, FanModeTab, ModalState, Page, ServiceRowView, SliderTarget,
    TextInputTarget, ToastKind,
};
use crate::theme::Color;

pub const HEADER_H: f32 = 54.0;
pub const NAV_H: f32 = 42.0;
pub const TOP_CHROME_H: f32 = HEADER_H + NAV_H;
pub const FOOTER_H: f32 = 46.0;
pub const PAD_X: f32 = 20.0;
pub const SCROLLBAR_W: f32 = 6.0;

pub const CURVE_TEMP_MIN: f32 = 30.0;
pub const CURVE_TEMP_MAX: f32 = 100.0;

pub const KB_COLOR_PRESETS: [([u8; 3], &str); 8] = [
    ([0xFF, 0xDD, 0x00], "bykyo"),
    ([0xF5, 0xF5, 0xF7], "White"),
    ([0x38, 0xBD, 0xF8], "Ice"),
    ([0x34, 0xD3, 0x99], "Emerald"),
    ([0xF8, 0x71, 0x71], "Crimson"),
    ([0xA8, 0x55, 0xF7], "Violet"),
    ([0xFB, 0x92, 0x3C], "Amber"),
    ([0x22, 0xD3, 0xEE], "Cyan"),
];

pub const KB_THEME_PRESETS: [(&str, [[u8; 3]; 4]); 4] = [
    (
        "bykyo Gold",
        [
            [0xFF, 0xDD, 0x00],
            [0xFF, 0xDD, 0x00],
            [0xF5, 0xF5, 0xF7],
            [0xFF, 0xDD, 0x00],
        ],
    ),
    (
        "Victus Ice",
        [
            [0x38, 0xBD, 0xF8],
            [0x22, 0xD3, 0xEE],
            [0xF5, 0xF5, 0xF7],
            [0x38, 0xBD, 0xF8],
        ],
    ),
    (
        "Cyber Neon",
        [
            [0xA8, 0x55, 0xF7],
            [0xEC, 0x48, 0x99],
            [0x22, 0xD3, 0xEE],
            [0xFF, 0xDD, 0x00],
        ],
    ),
    (
        "Stealth Red",
        [
            [0xDC, 0x26, 0x26],
            [0xEF, 0x44, 0x44],
            [0xEF, 0x44, 0x44],
            [0xDC, 0x26, 0x26],
        ],
    ),
];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionId {
    Lab(usize),
    Hall(crate::hall::Mode),
    HallFolder,
    HallChrome,
    SelectPage(Page),
    Language(Lang),
    OpenLanguageMenu,
    ReportDevice,
    RetryConnect,
    StartService,
    DismissOfflineBanner,
    DismissToast,
    DemoToggleOverride,
    DemoToggleLocked,

    // Status / Thermal
    SetThermalMode(ThermalMode),

    // Fans
    SelectFanMode(FanModeTab),
    ToggleFansLinked,
    ToggleSwapFans,
    StepManualRpm { visual: usize, delta: i32 },
    FocusInput(TextInputTarget),
    ApplyManualFans,
    CurveAddPoint(usize),
    CurveRemovePoint(usize),
    CurveReset(usize),
    ApplyCurveFans,

    // Profiles
    ApplyProfile(String),
    DeleteProfile(String),
    ExportProfile(String),
    ImportProfile,
    SaveProfile,
    ToggleAutoSwitchPower,
    CycleAcProfile,
    CycleBatteryProfile,

    // Keyboard
    SetKeyboardType(KeyboardType),
    KeyboardTogglePower(bool),
    KeyboardSelectZone(Option<usize>),
    KeyboardColorPreset(usize),
    KeyboardThemePreset(usize),
    ApplyKeyboard,

    // GPU
    SetGpuPower(GpuPower),
    RequestMuxMode(MuxMode),

    // UnbloatHP
    DisableRecommended,
    RollbackAll,
    ToggleService { name: String, disable: bool },

    // Settings
    SetTrayMode(TrayMode),
    SetTraySlotFan { slot: usize, visual_fan: usize },
    SetTrayTempDisplay(TrayTempDisplay),
    SetOmenKeyAction(OmenKeyAction),
    BrowseOmenTarget,
    ToggleStartWithWindows,
    ToggleStartMinimized,
    SetMinimizeOnClose(bool),
    ToggleCheckUpdatesOnStart,
    CheckUpdatesNow,
    OpenReleaseUrl,

    // Footer & Modals
    BuyMeACoffee,
    GitHubFeedback,
    ModalCancel,
    ModalConfirm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Danger,
    Subtle,
    SegmentActive,
    #[allow(dead_code)]
    SegmentInactive,
}

#[derive(Debug, Clone)]
pub struct ButtonItem {
    pub rect: Rect,
    pub label: String,
    pub action: ActionId,
    pub style: ButtonStyle,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct TabItem {
    pub page: Page,
    pub rect: Rect,
    pub label: String,
    pub active: bool,
    pub alert_dot: bool,
}

#[derive(Debug, Clone)]
pub struct MetricTile {
    pub rect: Rect,
    pub label: String,
    pub value: String,
    pub accent: bool,
    pub danger: bool,
}

#[derive(Debug, Clone)]
pub struct SliderItem {
    pub rect: Rect,
    pub track: Rect,
    pub value_01: f32,
    pub target: SliderTarget,
    pub enabled: bool,
    pub accent: Color,
}

#[derive(Debug, Clone)]
pub struct TextInputItem {
    pub rect: Rect,
    pub text: String,
    pub placeholder: String,
    pub target: TextInputTarget,
    pub focused: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct BannerLayout {
    pub rect: Rect,
    pub title: Option<String>,
    pub body: String,
    pub kind: ToastKind,
    pub buttons: Vec<ButtonItem>,
}

#[derive(Debug, Clone)]
pub struct FeatureChip {
    pub rect: Rect,
    pub label: String,
    pub verified: bool,
}

#[derive(Debug, Clone)]
pub struct StatusPageLayout {
    pub hw_card: Rect,
    pub override_box: Option<Rect>,
    pub metric_tiles: Vec<MetricTile>,
    pub mode_buttons: Vec<ButtonItem>,
    pub mode_note_rect: Rect,
    pub mode_note_text: String,
    pub mode_locked: bool,

    pub graph_card: Rect,
    pub graph_plot: Rect,

    pub features_card: Rect,
    pub feature_chips: Vec<FeatureChip>,
    pub features_note_rect: Option<Rect>,
}

#[derive(Debug, Clone)]
pub struct ManualFanPanel {
    pub visual_fan: usize,
    pub card: Rect,
    pub slider: SliderItem,
    pub dec_btn: ButtonItem,
    pub inc_btn: ButtonItem,
    pub input: TextInputItem,
}

#[derive(Debug, Clone)]
pub struct CurveFanPanel {
    pub visual_fan: usize,
    pub card: Rect,
    pub plot: Rect,
    pub add_btn: ButtonItem,
    pub del_btn: ButtonItem,
    pub reset_btn: ButtonItem,
}

impl CurveFanPanel {
    pub fn point_to_dip(&self, temp_c: u32, rpm: u32) -> (f32, f32) {
        let tx =
            ((temp_c as f32 - CURVE_TEMP_MIN) / (CURVE_TEMP_MAX - CURVE_TEMP_MIN)).clamp(0.0, 1.0);
        let ty = ((rpm as f32 - MIN_MANUAL_RPM as f32)
            / (MAX_MANUAL_RPM as f32 - MIN_MANUAL_RPM as f32))
            .clamp(0.0, 1.0);
        (
            self.plot.x + tx * self.plot.w,
            self.plot.bottom() - ty * self.plot.h,
        )
    }

    pub fn dip_to_point(&self, px: f32, py: f32) -> (u32, u32) {
        let tx = ((px - self.plot.x) / self.plot.w.max(1.0)).clamp(0.0, 1.0);
        let ty = ((self.plot.bottom() - py) / self.plot.h.max(1.0)).clamp(0.0, 1.0);
        let temp_c = (CURVE_TEMP_MIN + tx * (CURVE_TEMP_MAX - CURVE_TEMP_MIN)).round() as u32;
        let rpm =
            (MIN_MANUAL_RPM as f32 + ty * (MAX_MANUAL_RPM - MIN_MANUAL_RPM) as f32).round() as u32;
        (temp_c, rpm)
    }
}

#[derive(Debug, Clone)]
pub struct FansPageLayout {
    pub override_banner: Rect,
    pub locked_banner: Option<BannerLayout>,
    pub main_card: Rect,
    pub mode_buttons: Vec<ButtonItem>,
    pub link_btn: ButtonItem,
    pub swap_btn: ButtonItem,
    pub fan_readout_rects: [Rect; 2],
    pub manual_panels: Option<[ManualFanPanel; 2]>,
    pub manual_apply_btn: Option<ButtonItem>,
    pub curve_panels: Option<[CurveFanPanel; 2]>,
    pub curve_apply_btn: Option<ButtonItem>,
    pub mode_desc_rect: Option<Rect>,
}

#[derive(Debug, Clone)]
pub struct ProfileCardLayout {
    pub rect: Rect,
    pub display_name: String,
    pub description: String,
    pub is_builtin: bool,
    pub is_active: bool,
    pub apply_btn: ButtonItem,
    pub export_btn: ButtonItem,
    pub delete_btn: Option<ButtonItem>,
}

#[derive(Debug, Clone)]
pub struct ProfilesPageLayout {
    pub locked_banner: Option<BannerLayout>,
    pub profiles_card: Rect,
    pub cards: Vec<ProfileCardLayout>,
    pub save_row_y: f32,
    pub name_input: TextInputItem,
    pub save_btn: ButtonItem,
    pub import_btn: ButtonItem,

    pub power_card: Rect,
    pub power_toggle_btn: ButtonItem,
    pub ac_profile_btn: ButtonItem,
    pub battery_profile_btn: ButtonItem,
}

#[derive(Debug, Clone)]
pub struct KeyboardZoneTile {
    pub zone_idx: usize,
    pub rect: Rect,
    pub rgb: [u8; 3],
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct ColorSwatch {
    pub index: usize,
    pub rect: Rect,
    pub rgb: [u8; 3],
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct KeyboardPageLayout {
    pub locked_banner: Option<BannerLayout>,
    pub card: Rect,
    pub type_buttons: [ButtonItem; 3],
    pub on_btn: ButtonItem,
    pub off_btn: ButtonItem,
    pub apply_btn: ButtonItem,
    pub all_zones_btn: Option<ButtonItem>,
    pub zone_tiles: Vec<KeyboardZoneTile>,
    pub rgb_sliders: Option<[SliderItem; 3]>,
    pub preview_swatch: Option<Rect>,
    pub single_white_hint_rect: Option<Rect>,
    pub color_swatches: Vec<ColorSwatch>,
    pub theme_buttons: Vec<ButtonItem>,
}

#[derive(Debug, Clone)]
pub struct OptionCardItem {
    pub rect: Rect,
    pub title: String,
    pub desc: String,
    pub active: bool,
    pub enabled: bool,
    pub action: ActionId,
}

#[derive(Debug, Clone)]
pub struct GpuPageLayout {
    pub tiles: Vec<MetricTile>,
    pub power_card: Rect,
    pub power_locked_banner: Option<BannerLayout>,
    pub power_options: Vec<OptionCardItem>,
    pub mux_card: Rect,
    pub mux_locked_banner: Option<BannerLayout>,
    pub mux_warning_rect: Rect,
    pub mux_options: Vec<OptionCardItem>,
}

#[derive(Debug, Clone)]
pub struct ServiceRowLayout {
    pub rect: Rect,
    pub view: ServiceRowView,
    pub ram_text: String,
    pub action_btn: ButtonItem,
}

#[derive(Debug, Clone)]
pub struct UnbloatPageLayout {
    pub unbloat_card: Rect,
    pub unbloat_header_y: f32,
    pub ram_pills_y: f32,
    pub disable_rec_btn: ButtonItem,
    pub rollback_btn: ButtonItem,
    pub service_rows: Vec<ServiceRowLayout>,
}

#[derive(Debug, Clone)]
pub struct SettingsPageLayout {
    pub tray_card: Rect,
    pub tray_single_btn: ButtonItem,
    pub tray_two_btn: ButtonItem,
    pub tray_two_temps_btn: ButtonItem,
    pub slot1_left_btn: Option<ButtonItem>,
    pub slot1_right_btn: Option<ButtonItem>,
    pub slot2_left_btn: Option<ButtonItem>,
    pub slot2_right_btn: Option<ButtonItem>,
    pub tray_temp_btns: [ButtonItem; 3],
    pub swap_fans_btn: ButtonItem,
    pub preview_box: Rect,

    pub general_card: Rect,
    pub languages: [ButtonItem; i18n::LANG_COUNT],
    pub startup_btn: ButtonItem,
    pub start_min_btn: ButtonItem,
    pub close_tray_btn: ButtonItem,
    pub close_exit_btn: ButtonItem,
    pub omen_action_btns: [ButtonItem; 3],
    pub omen_target_input: Option<TextInputItem>,
    pub omen_browse_btn: Option<ButtonItem>,

    pub about_card: Rect,
    pub update_auto_btn: ButtonItem,
    pub check_updates_btn: ButtonItem,
    pub open_release_btn: Option<ButtonItem>,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum PageLayout {
    Lab(Vec<ButtonItem>, Rect, [f32; 4]),
    Hall([(Rect, ButtonItem); 3], ButtonItem, ButtonItem),
    Status(StatusPageLayout),
    Fans(Box<FansPageLayout>),
    Profiles(ProfilesPageLayout),
    Keyboard(KeyboardPageLayout),
    Gpu(GpuPageLayout),
    UnbloatHp(UnbloatPageLayout),
    Settings(Box<SettingsPageLayout>),
}

#[derive(Debug, Clone)]
pub struct ModalLayout {
    pub card: Rect,
    pub title: String,
    pub body: String,
    pub items: Vec<String>,
    pub note: Option<String>,
    pub is_danger_accent: bool,
    pub cancel_btn: ButtonItem,
    pub confirm_btn: ButtonItem,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HitResult {
    Action(ActionId),
    Slider(SliderTarget, f32),
    CurvePoint { visual_fan: usize, point_idx: usize },
}

pub struct UiLayout {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub content_viewport: Rect,
    pub content_height: f32,
    pub max_scroll: f32,
    pub scroll_y: f32,

    pub header_rect: Rect,
    pub report_btn: ButtonItem,
    pub lang_btn: ButtonItem,

    pub nav_rect: Rect,
    pub tabs: Vec<TabItem>,

    pub footer_rect: Rect,
    pub bmc_btn: ButtonItem,
    pub github_btn: ButtonItem,

    pub demo_banner: Option<BannerLayout>,
    pub connection_banner: Option<BannerLayout>,
    pub toast_banner: Option<BannerLayout>,

    pub page: PageLayout,
    pub modal: Option<ModalLayout>,
}

impl UiLayout {
    pub fn compute(state: &AppState, viewport_w: f32, viewport_h: f32) -> Self {
        let w = viewport_w.max(760.0);
        let h = viewport_h.max(500.0);
        let lang = state.lang();
        let s = i18n::strings(lang);

        let header_rect = Rect::new(0.0, 0.0, w, HEADER_H);
        let nav_rect = Rect::new(0.0, HEADER_H, w, NAV_H);
        let footer_rect = Rect::new(0.0, h - FOOTER_H, w, FOOTER_H);
        let content_viewport = Rect::new(
            0.0,
            TOP_CHROME_H,
            w,
            (h - TOP_CHROME_H - FOOTER_H).max(120.0),
        );

        // Header right-aligned controls
        let lang_btn_w = 76.0;
        let lang_h = 28.0;
        let lang_y = (HEADER_H - lang_h) * 0.5;
        let lang_x = w - PAD_X - lang_btn_w;
        let lang_btn = ButtonItem {
            rect: Rect::new(lang_x, lang_y, lang_btn_w, lang_h),
            label: format!("{} ▾", lang.code()),
            action: ActionId::OpenLanguageMenu,
            style: ButtonStyle::Secondary,
            enabled: true,
        };
        let report_rect = Rect::new(lang_x - 158.0, lang_y, 148.0, lang_h);
        let report_btn = ButtonItem {
            rect: report_rect,
            label: s.report_device.into(),
            action: ActionId::ReportDevice,
            style: ButtonStyle::Secondary,
            enabled: !state.busy,
        };

        // 9 navigation tabs
        let tab_labels = [
            (Page::Status, s.tab_status),
            (Page::Fans, s.tab_fans),
            (Page::Profiles, s.tab_profiles),
            (Page::Keyboard, s.tab_keyboard),
            (Page::Gpu, s.tab_gpu),
            (Page::UnbloatHp, s.tab_unbloat),
            (Page::Hall, "Hall"),
            (Page::Lab, "Lab"),
            (Page::Settings, s.tab_settings),
        ];
        let tabs_inner_w = w - PAD_X * 2.0;
        let tab_w = tabs_inner_w / tab_labels.len() as f32;
        let mut tabs = Vec::with_capacity(tab_labels.len());
        for (i, (page, label)) in tab_labels.into_iter().enumerate() {
            tabs.push(TabItem {
                page,
                rect: Rect::new(PAD_X + i as f32 * tab_w, HEADER_H, tab_w, NAV_H),
                label: label.into(),
                active: state.page == page,
                alert_dot: page == Page::Fans && state.thermal_override_active(),
            });
        }

        // Fixed footer buttons (mandatory Buy Me a Coffee + GitHub Feedback)
        let foot_btn_h = 28.0;
        let foot_btn_y = footer_rect.y + (FOOTER_H - foot_btn_h) * 0.5;
        let gh_w = if lang == Lang::Tr { 212.0 } else { 150.0 };
        let bmc_w = 148.0;
        let github_rect = Rect::new(w - PAD_X - gh_w, foot_btn_y, gh_w, foot_btn_h);
        let bmc_rect = Rect::new(github_rect.x - 8.0 - bmc_w, foot_btn_y, bmc_w, foot_btn_h);

        let bmc_btn = ButtonItem {
            rect: bmc_rect,
            label: s.btn_buy_me_a_coffee.into(),
            action: ActionId::BuyMeACoffee,
            style: ButtonStyle::Primary,
            enabled: true,
        };
        let github_btn = ButtonItem {
            rect: github_rect,
            label: s.btn_github_feedback.into(),
            action: ActionId::GitHubFeedback,
            style: ButtonStyle::Secondary,
            enabled: true,
        };

        // Scrollable content area
        let card_x = PAD_X;
        let card_w = w - PAD_X * 2.0 - 4.0;
        let mut y = 14.0;

        // 1. Demo banner with quick simulation toggles
        let demo_banner = if state.demo_mode {
            let bh = 36.0;
            let rect = Rect::new(card_x, y, card_w, bh);
            let lock_w = if lang == Lang::Tr { 114.0 } else { 118.0 };
            let ov_w = if lang == Lang::Tr { 114.0 } else { 122.0 };
            let lock_btn = ButtonItem {
                rect: Rect::new(rect.right() - 8.0 - lock_w, rect.y + 5.0, lock_w, 26.0),
                label: s.demo_sim_locked.into(),
                action: ActionId::DemoToggleLocked,
                style: if state.demo_locked {
                    ButtonStyle::SegmentActive
                } else {
                    ButtonStyle::Subtle
                },
                enabled: true,
            };
            let ov_btn = ButtonItem {
                rect: Rect::new(lock_btn.rect.x - 6.0 - ov_w, rect.y + 5.0, ov_w, 26.0),
                label: s.demo_sim_override.into(),
                action: ActionId::DemoToggleOverride,
                style: if state.demo_override {
                    ButtonStyle::Danger
                } else {
                    ButtonStyle::Subtle
                },
                enabled: true,
            };
            y += bh + 10.0;
            Some(BannerLayout {
                rect,
                title: None,
                body: s.demo_banner.into(),
                kind: ToastKind::Warning,
                buttons: vec![ov_btn, lock_btn],
            })
        } else {
            None
        };

        // 2. Service offline / security banner
        let connection_banner = match &state.connection {
            ConnectionState::ServiceNotRunning(_)
                if state.offline_banner_dismissed
                    || matches!(state.page, Page::Hall | Page::Lab | Page::Settings) =>
            {
                None
            }
            ConnectionState::ServiceNotRunning(_) => {
                let bh = 66.0;
                let rect = Rect::new(card_x, y, card_w, bh);
                let dismiss_w = 72.0;
                let start_w = 136.0;
                let dismiss_btn = ButtonItem {
                    rect: Rect::new(rect.right() - 12.0 - dismiss_w, rect.y + 18.0, dismiss_w, 30.0),
                    label: s.dismiss.into(),
                    action: ActionId::DismissOfflineBanner,
                    style: ButtonStyle::Subtle,
                    enabled: true,
                };
                let start_btn = ButtonItem {
                    rect: Rect::new(
                        dismiss_btn.rect.x - 8.0 - start_w,
                        rect.y + 18.0,
                        start_w,
                        30.0,
                    ),
                    label: s.start_service.into(),
                    action: ActionId::StartService,
                    style: ButtonStyle::Primary,
                    enabled: !state.busy,
                };
                y += bh + 10.0;
                Some(BannerLayout {
                    rect,
                    title: Some(s.offline_title.into()),
                    body: s.offline_body.into(),
                    kind: ToastKind::Warning,
                    buttons: vec![start_btn, dismiss_btn],
                })
            }
            ConnectionState::SecurityRejected(detail) => {
                let bh = 66.0;
                let rect = Rect::new(card_x, y, card_w, bh);
                let btn = ButtonItem {
                    rect: Rect::new(rect.right() - 124.0, rect.y + 18.0, 110.0, 30.0),
                    label: s.retry_connect.into(),
                    action: ActionId::RetryConnect,
                    style: ButtonStyle::Secondary,
                    enabled: !state.busy,
                };
                y += bh + 10.0;
                Some(BannerLayout {
                    rect,
                    title: Some(s.security_title.into()),
                    body: detail.clone(),
                    kind: ToastKind::Error,
                    buttons: vec![btn],
                })
            }
            ConnectionState::Error(detail) => {
                let bh = 54.0;
                let rect = Rect::new(card_x, y, card_w, bh);
                let btn = ButtonItem {
                    rect: Rect::new(rect.right() - 124.0, rect.y + 12.0, 110.0, 30.0),
                    label: s.retry_connect.into(),
                    action: ActionId::RetryConnect,
                    style: ButtonStyle::Secondary,
                    enabled: !state.busy,
                };
                y += bh + 10.0;
                Some(BannerLayout {
                    rect,
                    title: None,
                    body: detail.clone(),
                    kind: ToastKind::Error,
                    buttons: vec![btn],
                })
            }
            _ => None,
        };

        // 3. Transient toast
        let toast_banner = state.toast.as_ref().map(|toast| {
            let bh = 36.0;
            let rect = Rect::new(card_x, y, card_w, bh);
            let btn = ButtonItem {
                rect: Rect::new(rect.right() - 78.0, rect.y + 5.0, 68.0, 26.0),
                label: s.dismiss.into(),
                action: ActionId::DismissToast,
                style: ButtonStyle::Subtle,
                enabled: true,
            };
            y += bh + 10.0;
            BannerLayout {
                rect,
                title: None,
                body: toast.text.resolve(lang),
                kind: toast.kind,
                buttons: vec![btn],
            }
        });

        // 4. Active page layout
        let (page, end_y) = match state.page {
            Page::Lab => {
                let width = (card_w - 52.0) / 3.0;
                const GROUPS: [&[usize]; 4] = [
                    &[0, 1, 2, 3, 4, 5, 28],
                    &[6, 7, 8, 9, 10, 11],
                    &[12, 13, 14, 15, 16, 26, 17, 25, 27],
                    &[18, 19, 24, 20, 21, 22, 23],
                ];
                let mut section_ys = [0.0_f32; 4];
                let mut buttons = Vec::with_capacity(29);
                let mut cy = 48.0_f32;
                for (g_idx, ids) in GROUPS.iter().enumerate() {
                    section_ys[g_idx] = cy;
                    cy += 28.0;
                    for (slot, &id) in ids.iter().enumerate() {
                        let row = slot / 3;
                        let col = slot % 3;
                        let top = y + cy + row as f32 * 43.0;
                        let demo_ok = matches!(id, 0..=4 | 9 | 11 | 28);
                        buttons.push(ButtonItem {
                            rect: Rect::new(
                                card_x + 16.0 + col as f32 * (width + 10.0),
                                top,
                                width,
                                35.0,
                            ),
                            label: crate::lab::label(state, id),
                            action: ActionId::Lab(id),
                            enabled: !state.busy && (!state.demo_mode || demo_ok),
                            style: if crate::lab::enabled(state, id) {
                                ButtonStyle::SegmentActive
                            } else {
                                ButtonStyle::Secondary
                            },
                        });
                    }
                    let rows = ids.len().div_ceil(3);
                    cy += rows as f32 * 43.0 + 12.0;
                }
                let card_h = cy + 6.0;
                (
                    PageLayout::Lab(buttons, Rect::new(card_x, y, card_w, card_h), section_ys),
                    y + card_h,
                )
            }
            Page::Hall => {
                let cards = crate::hall::Mode::ALL.map(|mode| {
                    let top = y + mode as usize as f32 * 184.0;
                    let active = state.hall.active == Some(mode);
                    let label = if active {
                        lang.pick([
                            "Durdur", "Stop", "Stopp", "Стоп", "إيقاف", "Ustavi", "Detener",
                            "停止", "Parar", "Parar", "Arrêter", "रोकें",
                        ])
                    } else {
                        lang.pick([
                            "Başlat", "Start", "Start", "Начать", "ابدأ", "Zaženi", "Iniciar",
                            "开始", "Iniciar", "Iniciar", "Démarrer", "शुरू करें",
                        ])
                    };
                    (
                        Rect::new(card_x, top, card_w, 172.0),
                        ButtonItem {
                            rect: Rect::new(card_x + card_w - 132.0, top + 14.0, 114.0, 32.0),
                            label: label.into(),
                            action: ActionId::Hall(mode),
                            style: ButtonStyle::Primary,
                            enabled: !state.demo_mode && (active || state.hall.active.is_none()),
                        },
                    )
                });
                let folder = ButtonItem {
                    rect: Rect::new(card_x + card_w - 196., y + 552., 196., 32.),
                    label: lang
                        .pick([
                            "Günlükleri aç",
                            "Open logs",
                            "Protokolle",
                            "Журналы",
                            "فتح السجلات",
                            "Odpri dnevnike",
                            "Abrir registros",
                            "打开日志",
                            "Abrir registos",
                            "Abrir logs",
                            "Ouvrir journaux",
                            "लॉग खोलें",
                        ])
                        .into(),
                    action: ActionId::HallFolder,
                    style: ButtonStyle::Secondary,
                    enabled: crate::hall::folder().is_some_and(|p| p.is_dir()),
                };
                let chrome = ButtonItem {
                    rect: Rect::new(card_x + card_w - 312., y + 14., 170., 32.),
                    label: lang
                        .pick([
                            "Chrome testi",
                            "Chrome test",
                            "Chrome-Test",
                            "Тест Chrome",
                            "اختبار Chrome",
                            "Chrome test",
                            "Prueba Chrome",
                            "Chrome 测试",
                            "Teste Chrome",
                            "Teste Chrome",
                            "Test Chrome",
                            "Chrome परीक्षण",
                        ])
                        .into(),
                    action: ActionId::HallChrome,
                    style: ButtonStyle::Secondary,
                    enabled: !state.demo_mode && state.hall.active.is_none(),
                };
                (PageLayout::Hall(cards, folder, chrome), y + 594.0)
            }
            Page::Status => {
                let (p, ny) = compute_status_page(state, card_x, y, card_w);
                (PageLayout::Status(p), ny)
            }
            Page::Fans => {
                let (p, ny) = compute_fans_page(state, card_x, y, card_w);
                (PageLayout::Fans(Box::new(p)), ny)
            }
            Page::Profiles => {
                let (p, ny) = compute_profiles_page(state, card_x, y, card_w);
                (PageLayout::Profiles(p), ny)
            }
            Page::Keyboard => {
                let (p, ny) = compute_keyboard_page(state, card_x, y, card_w);
                (PageLayout::Keyboard(p), ny)
            }
            Page::Gpu => {
                let (p, ny) = compute_gpu_page(state, card_x, y, card_w);
                (PageLayout::Gpu(p), ny)
            }
            Page::UnbloatHp => {
                let (p, ny) = compute_unbloat_page(state, card_x, y, card_w);
                (PageLayout::UnbloatHp(p), ny)
            }
            Page::Settings => {
                let (p, ny) = compute_settings_page(state, card_x, y, card_w);
                (PageLayout::Settings(Box::new(p)), ny)
            }
        };

        let content_height = end_y + 16.0;
        let max_scroll = (content_height - content_viewport.h).max(0.0);
        let scroll_y = state.scroll_y.clamp(0.0, max_scroll);

        // 5. Modal overlay
        let modal = compute_modal(state, w, h);

        Self {
            viewport_w: w,
            viewport_h: h,
            content_viewport,
            content_height,
            max_scroll,
            scroll_y,
            header_rect,
            report_btn,
            lang_btn,
            nav_rect,
            tabs,
            footer_rect,
            bmc_btn,
            github_btn,
            demo_banner,
            connection_banner,
            toast_banner,
            page,
            modal,
        }
    }

    /// Hit-tests window-space point `(px, py)` for clicks or drag initiation.
    pub fn hit_test_detailed(&self, state: &AppState, px: f32, py: f32) -> Option<HitResult> {
        if let Some(modal) = &self.modal {
            if modal.confirm_btn.enabled && modal.confirm_btn.rect.contains(px, py) {
                return Some(HitResult::Action(modal.confirm_btn.action.clone()));
            }
            if modal.cancel_btn.enabled && modal.cancel_btn.rect.contains(px, py) {
                return Some(HitResult::Action(modal.cancel_btn.action.clone()));
            }
            if !modal.card.contains(px, py) {
                return Some(HitResult::Action(ActionId::ModalCancel));
            }
            return None;
        }

        // Fixed header
        for btn in [&self.lang_btn, &self.report_btn] {
            if btn.enabled && btn.rect.contains(px, py) {
                return Some(HitResult::Action(btn.action.clone()));
            }
        }

        // Fixed nav tabs
        for tab in &self.tabs {
            if tab.rect.contains(px, py) {
                return Some(HitResult::Action(ActionId::SelectPage(tab.page)));
            }
        }

        // Fixed footer
        for btn in [&self.bmc_btn, &self.github_btn] {
            if btn.enabled && btn.rect.contains(px, py) {
                return Some(HitResult::Action(btn.action.clone()));
            }
        }

        if !self.content_viewport.contains(px, py) {
            return None;
        }
        let cy = py - self.content_viewport.y + self.scroll_y;

        // Top banners
        for banner in [
            self.demo_banner.as_ref(),
            self.connection_banner.as_ref(),
            self.toast_banner.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            for btn in &banner.buttons {
                if btn.enabled && btn.rect.contains(px, cy) {
                    return Some(HitResult::Action(btn.action.clone()));
                }
            }
        }

        match &self.page {
            PageLayout::Lab(btns, _, _) => {
                for btn in btns {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Hall(cards, folder, chrome) => {
                if chrome.enabled && chrome.rect.contains(px, cy) {
                    return Some(HitResult::Action(ActionId::HallChrome));
                }
                if folder.enabled && folder.rect.contains(px, cy) {
                    return Some(HitResult::Action(ActionId::HallFolder));
                }
                for (_, btn) in cards {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Status(p) => {
                for btn in &p.mode_buttons {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Fans(p) => {
                if let Some(b) = &p.locked_banner {
                    for btn in &b.buttons {
                        if btn.enabled && btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(btn.action.clone()));
                        }
                    }
                }
                for btn in &p.mode_buttons {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                for btn in [&p.link_btn, &p.swap_btn] {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                if let Some(panels) = &p.manual_panels {
                    for panel in panels {
                        if panel.slider.enabled && panel.slider.rect.contains(px, cy) {
                            let v = ((px - panel.slider.track.x) / panel.slider.track.w.max(1.0))
                                .clamp(0.0, 1.0);
                            return Some(HitResult::Slider(panel.slider.target, v));
                        }
                        if panel.dec_btn.enabled && panel.dec_btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(panel.dec_btn.action.clone()));
                        }
                        if panel.inc_btn.enabled && panel.inc_btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(panel.inc_btn.action.clone()));
                        }
                        if panel.input.enabled && panel.input.rect.contains(px, cy) {
                            return Some(HitResult::Action(ActionId::FocusInput(
                                panel.input.target,
                            )));
                        }
                    }
                }
                if let Some(btn) = &p.manual_apply_btn {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                if let Some(panels) = &p.curve_panels {
                    let fan_writable = state.feature_writable(Feature::Fan);
                    for panel in panels {
                        if fan_writable {
                            // Check point handles first
                            let pts = state.curve_for_visual(panel.visual_fan);
                            let mut best: Option<(usize, f32)> = None;
                            for (idx, pt) in pts.iter().enumerate() {
                                let (gx, gy) = panel.point_to_dip(pt.temp_c, pt.rpm);
                                let d = (px - gx).hypot(cy - gy);
                                if d <= 13.0 && best.is_none_or(|(_, bd)| d < bd) {
                                    best = Some((idx, d));
                                }
                            }
                            if let Some((idx, _)) = best {
                                return Some(HitResult::CurvePoint {
                                    visual_fan: panel.visual_fan,
                                    point_idx: idx,
                                });
                            }
                        }
                        for btn in [&panel.add_btn, &panel.del_btn, &panel.reset_btn] {
                            if btn.enabled && btn.rect.contains(px, cy) {
                                return Some(HitResult::Action(btn.action.clone()));
                            }
                        }
                    }
                }
                if let Some(btn) = &p.curve_apply_btn {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Profiles(p) => {
                if let Some(b) = &p.locked_banner {
                    for btn in &b.buttons {
                        if btn.enabled && btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(btn.action.clone()));
                        }
                    }
                }
                for card in &p.cards {
                    if card.apply_btn.enabled && card.apply_btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(card.apply_btn.action.clone()));
                    }
                    if card.export_btn.enabled && card.export_btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(card.export_btn.action.clone()));
                    }
                    if let Some(del) = &card.delete_btn {
                        if del.enabled && del.rect.contains(px, cy) {
                            return Some(HitResult::Action(del.action.clone()));
                        }
                    }
                }
                if p.name_input.enabled && p.name_input.rect.contains(px, cy) {
                    return Some(HitResult::Action(ActionId::FocusInput(p.name_input.target)));
                }
                if p.save_btn.enabled && p.save_btn.rect.contains(px, cy) {
                    return Some(HitResult::Action(p.save_btn.action.clone()));
                }
                if p.import_btn.enabled && p.import_btn.rect.contains(px, cy) {
                    return Some(HitResult::Action(p.import_btn.action.clone()));
                }
                for btn in [
                    &p.power_toggle_btn,
                    &p.ac_profile_btn,
                    &p.battery_profile_btn,
                ] {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Keyboard(p) => {
                if let Some(b) = &p.locked_banner {
                    for btn in &b.buttons {
                        if btn.enabled && btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(btn.action.clone()));
                        }
                    }
                }
                for btn in &p.type_buttons {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                for btn in [Some(&p.on_btn), Some(&p.off_btn), Some(&p.apply_btn), p.all_zones_btn.as_ref()]
                    .into_iter()
                    .flatten()
                {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                if state.feature_writable(Feature::Keyboard) {
                    for z in &p.zone_tiles {
                        if z.rect.contains(px, cy) {
                            return Some(HitResult::Action(ActionId::KeyboardSelectZone(Some(
                                z.zone_idx,
                            ))));
                        }
                    }
                }
                if let Some(sliders) = &p.rgb_sliders {
                    for sl in sliders {
                        if sl.enabled && sl.rect.contains(px, cy) {
                            let v = ((px - sl.track.x) / sl.track.w.max(1.0)).clamp(0.0, 1.0);
                            return Some(HitResult::Slider(sl.target, v));
                        }
                    }
                }
                for sw in &p.color_swatches {
                    if sw.enabled && sw.rect.contains(px, cy) {
                        return Some(HitResult::Action(ActionId::KeyboardColorPreset(sw.index)));
                    }
                }
                for btn in &p.theme_buttons {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
            PageLayout::Gpu(p) => {
                for b in [&p.power_locked_banner, &p.mux_locked_banner]
                    .into_iter()
                    .flatten()
                {
                    for btn in &b.buttons {
                        if btn.enabled && btn.rect.contains(px, cy) {
                            return Some(HitResult::Action(btn.action.clone()));
                        }
                    }
                }
                for opt in p.power_options.iter().chain(p.mux_options.iter()) {
                    if opt.enabled && opt.rect.contains(px, cy) {
                        return Some(HitResult::Action(opt.action.clone()));
                    }
                }
            }
            PageLayout::UnbloatHp(p) => {
                for btn in [&p.disable_rec_btn, &p.rollback_btn] {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
                for row in &p.service_rows {
                    if row.action_btn.enabled && row.action_btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(row.action_btn.action.clone()));
                    }
                }
            }
            PageLayout::Settings(p) => {
                if let Some(inp) = &p.omen_target_input {
                    if inp.enabled && inp.rect.contains(px, cy) {
                        return Some(HitResult::Action(ActionId::FocusInput(inp.target)));
                    }
                }
                let btns = [
                    Some(&p.tray_single_btn),
                    Some(&p.tray_two_btn),
                    Some(&p.tray_two_temps_btn),
                    p.slot1_left_btn.as_ref(),
                    p.slot1_right_btn.as_ref(),
                    p.slot2_left_btn.as_ref(),
                    p.slot2_right_btn.as_ref(),
                    Some(&p.tray_temp_btns[0]),
                    Some(&p.tray_temp_btns[1]),
                    Some(&p.tray_temp_btns[2]),
                    Some(&p.swap_fans_btn),
                    Some(&p.startup_btn),
                    Some(&p.start_min_btn),
                    Some(&p.close_tray_btn),
                    Some(&p.close_exit_btn),
                    Some(&p.omen_action_btns[0]),
                    Some(&p.omen_action_btns[1]),
                    Some(&p.omen_action_btns[2]),
                    p.omen_browse_btn.as_ref(),
                    Some(&p.update_auto_btn),
                    Some(&p.check_updates_btn),
                    p.open_release_btn.as_ref(),
                ];
                for btn in btns.into_iter().flatten().chain(&p.languages) {
                    if btn.enabled && btn.rect.contains(px, cy) {
                        return Some(HitResult::Action(btn.action.clone()));
                    }
                }
            }
        }

        None
    }

    pub fn hit_test(&self, state: &AppState, px: f32, py: f32) -> Option<ActionId> {
        match self.hit_test_detailed(state, px, py) {
            Some(HitResult::Action(a)) => Some(a),
            _ => None,
        }
    }

    /// Finds the slider track rectangle for a given `SliderTarget` (for active drag updates).
    pub fn slider_track(&self, target: SliderTarget) -> Option<Rect> {
        match &self.page {
            PageLayout::Fans(p) => {
                if let Some(panels) = &p.manual_panels {
                    for panel in panels {
                        if panel.slider.target == target {
                            return Some(panel.slider.track);
                        }
                    }
                }
                None
            }
            PageLayout::Keyboard(p) => {
                if let Some(sliders) = &p.rgb_sliders {
                    for sl in sliders {
                        if sl.target == target {
                            return Some(sl.track);
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn curve_panel(&self, visual_fan: usize) -> Option<&CurveFanPanel> {
        if let PageLayout::Fans(p) = &self.page {
            if let Some(panels) = &p.curve_panels {
                return panels.iter().find(|c| c.visual_fan == visual_fan);
            }
        }
        None
    }
}

fn feature_locked_banner(feature: Feature, lang: Lang, x: f32, y: f32, w: f32) -> BannerLayout {
    let s = i18n::strings(lang);
    let h = 54.0;
    let bw = 112.0;
    let bh = 30.0;
    let action = if feature == Feature::Fan {
        ActionId::Lab(8)
    } else {
        ActionId::Lab(7)
    };
    BannerLayout {
        rect: Rect::new(x, y, w, h),
        title: None,
        body: i18n::feature_locked_reason(feature, lang),
        kind: ToastKind::Warning,
        buttons: vec![ButtonItem {
            rect: Rect::new(x + w - bw - 12.0, y + (h - bh) * 0.5, bw, bh),
            label: s.verify_button.into(),
            action,
            style: ButtonStyle::Primary,
            enabled: true,
        }],
    }
}

fn compute_status_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (StatusPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    // 1. Hardware Summary & Thermal Mode card
    let hw_y = y;
    let mut cy = hw_y + 48.0;

    let override_box = if state.thermal_override_active() {
        let r = Rect::new(inner_x, cy, inner_w, 48.0);
        cy += 58.0;
        Some(r)
    } else {
        None
    };

    // 3x2 metric grid
    let gap = 10.0;
    let tile_w = (inner_w - gap * 2.0) / 3.0;
    let tile_h = 58.0;
    let cpu_hot = state
        .status
        .as_ref()
        .and_then(|st| st.cpu_temp_c)
        .is_some_and(|t| t >= 90);
    let gpu_hot = state
        .status
        .as_ref()
        .and_then(|st| st.gpu_temp_c)
        .is_some_and(|t| t >= 84);

    let metric_tiles = vec![
        MetricTile {
            rect: Rect::new(inner_x, cy, tile_w, tile_h),
            label: s.metric_cpu_temp.into(),
            value: state.format_cpu_temp(),
            accent: false,
            danger: cpu_hot,
        },
        MetricTile {
            rect: Rect::new(inner_x + (tile_w + gap), cy, tile_w, tile_h),
            label: s.metric_gpu_temp.into(),
            value: state.format_gpu_temp(),
            accent: false,
            danger: gpu_hot,
        },
        MetricTile {
            rect: Rect::new(inner_x + (tile_w + gap) * 2.0, cy, tile_w, tile_h),
            label: s.metric_gpu_power.into(),
            value: state.format_gpu_power(),
            accent: false,
            danger: false,
        },
        MetricTile {
            rect: Rect::new(inner_x, cy + tile_h + gap, tile_w, tile_h),
            label: format!(
                "{} · {}",
                s.metric_fan_left,
                if state.visual_to_hw_fan(0) == 0 { "CPU" } else { "GPU" }
            ),
            value: state.format_fan_visual(0),
            accent: false,
            danger: state.thermal_override_active(),
        },
        MetricTile {
            rect: Rect::new(inner_x + (tile_w + gap), cy + tile_h + gap, tile_w, tile_h),
            label: format!(
                "{} · {}",
                s.metric_fan_right,
                if state.visual_to_hw_fan(1) == 0 { "CPU" } else { "GPU" }
            ),
            value: state.format_fan_visual(1),
            accent: false,
            danger: state.thermal_override_active(),
        },
        MetricTile {
            rect: Rect::new(
                inner_x + (tile_w + gap) * 2.0,
                cy + tile_h + gap,
                tile_w,
                tile_h,
            ),
            label: s.metric_mode.into(),
            value: i18n::thermal_mode_label(state.current_mode(), lang).to_string(),
            accent: state.current_mode().is_some(),
            danger: false,
        },
    ];
    cy += tile_h * 2.0 + gap + 14.0;

    let thermal_ok = state.feature_writable(Feature::Thermal);
    let active_mode = state.current_mode();
    let modes = [
        (ThermalMode::Auto, s.mode_auto),
        (ThermalMode::Performance, s.mode_performance),
        (ThermalMode::Max, s.mode_max),
    ];
    let mut mode_buttons = Vec::with_capacity(3);
    let mut bx = inner_x + 150.0;
    for (mode, label) in modes {
        mode_buttons.push(ButtonItem {
            rect: Rect::new(bx, cy, 112.0, 32.0),
            label: label.into(),
            action: ActionId::SetThermalMode(mode),
            style: if active_mode == Some(mode) {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: thermal_ok,
        });
        bx += 120.0;
    }

    let mode_locked = !state.has_feature(Feature::Thermal);
    let mode_note_rect = Rect::new(inner_x, cy + 40.0, inner_w, 32.0);
    let mode_note_text = if mode_locked {
        i18n::feature_locked_reason(Feature::Thermal, lang)
    } else {
        s.thermal_verified_hint.to_string()
    };

    let hw_h = (mode_note_rect.bottom() + 12.0) - hw_y;
    let hw_card = Rect::new(card_x, hw_y, card_w, hw_h);
    y = hw_card.bottom() + 12.0;

    // 2. Temperature History Graph Card
    let graph_y = y;
    let graph_plot = Rect::new(inner_x + 36.0, graph_y + 62.0, inner_w - 46.0, 160.0);
    let graph_h = (graph_plot.bottom() + 26.0) - graph_y;
    let graph_card = Rect::new(card_x, graph_y, card_w, graph_h);
    y = graph_card.bottom() + 12.0;

    // 3. Verified Features Overview Card
    let feat_y = y;
    let all_feats = [
        Feature::Thermal,
        Feature::Fan,
        Feature::GpuPower,
        Feature::Keyboard,
        Feature::Mux,
    ];
    let chip_gap = 8.0;
    let chip_w = (inner_w - chip_gap * 4.0) / 5.0;
    let chip_y = feat_y + 44.0;
    let mut feature_chips = Vec::with_capacity(5);
    let mut any_locked = false;
    for (i, f) in all_feats.into_iter().enumerate() {
        let verified = state.has_feature(f);
        if !verified {
            any_locked = true;
        }
        feature_chips.push(FeatureChip {
            rect: Rect::new(
                inner_x + i as f32 * (chip_w + chip_gap),
                chip_y,
                chip_w,
                44.0,
            ),
            label: i18n::feature_name(f, lang).into(),
            verified,
        });
    }
    let (features_note_rect, feat_end) = if any_locked {
        let nr = Rect::new(inner_x, chip_y + 52.0, inner_w, 22.0);
        (Some(nr), nr.bottom() + 12.0)
    } else {
        (None, chip_y + 56.0)
    };
    let features_card = Rect::new(card_x, feat_y, card_w, feat_end - feat_y);
    y = features_card.bottom();

    (
        StatusPageLayout {
            hw_card,
            override_box,
            metric_tiles,
            mode_buttons,
            mode_note_rect,
            mode_note_text,
            mode_locked,
            graph_card,
            graph_plot,
            features_card,
            feature_chips,
            features_note_rect,
        },
        y,
    )
}

fn compute_fans_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (FansPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    let ov_h = if state.thermal_override_active() {
        56.0
    } else {
        36.0
    };
    let override_banner = Rect::new(card_x, y, card_w, ov_h);
    y += ov_h + 10.0;

    let fan_writable = state.feature_writable(Feature::Fan);
    let auto_max_writable = fan_writable || state.feature_writable(Feature::Thermal);
    let locked_banner = if !state.has_feature(Feature::Fan) {
        let b = feature_locked_banner(Feature::Fan, lang, card_x, y, card_w);
        y += b.rect.h + 10.0;
        Some(b)
    } else {
        None
    };

    let card_y = y;
    let mut cy = card_y + 46.0;

    // Mode tabs + Link + Swap row
    let mode_specs = [
        (FanModeTab::Auto, s.fan_mode_auto, 102.0),
        (FanModeTab::Max, s.fan_mode_max, 76.0),
        (FanModeTab::Manual, s.fan_mode_manual, 108.0),
        (FanModeTab::Curve, s.fan_mode_curve, 108.0),
    ];
    let mut mode_buttons = Vec::with_capacity(4);
    let mut bx = inner_x;
    for (tab, label, bw) in mode_specs {
        let tab_writable = match tab {
            FanModeTab::Auto | FanModeTab::Max => auto_max_writable,
            FanModeTab::Manual | FanModeTab::Curve => fan_writable,
        };
        mode_buttons.push(ButtonItem {
            rect: Rect::new(bx, cy, bw, 30.0),
            label: label.into(),
            action: ActionId::SelectFanMode(tab),
            style: if state.fan_mode_tab == tab {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: tab_writable || tab == state.fan_mode_tab,
        });
        bx += bw + 6.0;
    }

    let swap_w = if lang == Lang::Tr { 132.0 } else { 134.0 };
    let link_w = if lang == Lang::Tr { 120.0 } else { 112.0 };
    let swap_btn = ButtonItem {
        rect: Rect::new(inner_x + inner_w - swap_w, cy, swap_w, 30.0),
        label: s.fan_swap_lr.into(),
        action: ActionId::ToggleSwapFans,
        style: if state.settings.swap_fans {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    let link_btn = ButtonItem {
        rect: Rect::new(swap_btn.rect.x - 8.0 - link_w, cy, link_w, 30.0),
        label: if state.fans_linked {
            s.fan_linked.into()
        } else {
            s.fan_unlinked.into()
        },
        action: ActionId::ToggleFansLinked,
        style: if state.fans_linked {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    cy += 42.0;

    // Live Left / Right fan header strip
    let col_gap = 12.0;
    let col_w = (inner_w - col_gap) * 0.5;
    let fan_readout_rects = [
        Rect::new(inner_x, cy, col_w, 56.0),
        Rect::new(inner_x + col_w + col_gap, cy, col_w, 56.0),
    ];
    cy += 82.0;

    let mut manual_panels = None;
    let mut manual_apply_btn = None;
    let mut curve_panels = None;
    let mut curve_apply_btn = None;
    let mut mode_desc_rect = None;

    match state.fan_mode_tab {
        FanModeTab::Auto | FanModeTab::Max => {
            let desc_r = Rect::new(inner_x, cy, inner_w, 48.0);
            cy = desc_r.bottom() + 12.0;
            mode_desc_rect = Some(desc_r);
        }
        FanModeTab::Manual => {
            let panel_h = 126.0;
            let make_manual = |visual: usize, px: f32| -> ManualFanPanel {
                let card = Rect::new(px, cy, col_w, panel_h);
                let rpm = state.manual_rpm_for_visual(visual);
                let norm = ((rpm as f32 - MIN_MANUAL_RPM as f32)
                    / (MAX_MANUAL_RPM - MIN_MANUAL_RPM) as f32)
                    .clamp(0.0, 1.0);
                let track = Rect::new(px + 14.0, cy + 44.0, col_w - 28.0, 8.0);
                let slider_hit = Rect::new(track.x - 6.0, track.y - 10.0, track.w + 12.0, 28.0);
                let slider = SliderItem {
                    rect: slider_hit,
                    track,
                    value_01: norm,
                    target: SliderTarget::FanManual(visual),
                    enabled: fan_writable,
                    accent: crate::theme::ACCENT,
                };
                let row_y = cy + 80.0;
                let dec_btn = ButtonItem {
                    rect: Rect::new(px + 14.0, row_y, 54.0, 30.0),
                    label: "-100".into(),
                    action: ActionId::StepManualRpm {
                        visual,
                        delta: -100,
                    },
                    style: ButtonStyle::Secondary,
                    enabled: fan_writable,
                };
                let inc_btn = ButtonItem {
                    rect: Rect::new(px + col_w - 14.0 - 54.0, row_y, 54.0, 30.0),
                    label: "+100".into(),
                    action: ActionId::StepManualRpm { visual, delta: 100 },
                    style: ButtonStyle::Secondary,
                    enabled: fan_writable,
                };
                let target = TextInputTarget::FanRpm(visual);
                let focused = state.active_input == Some(target);
                let text = if focused {
                    state.input_buf.clone()
                } else {
                    rpm.to_string()
                };
                let input = TextInputItem {
                    rect: Rect::new(
                        dec_btn.rect.right() + 8.0,
                        row_y,
                        (inc_btn.rect.x - 8.0 - (dec_btn.rect.right() + 8.0)).max(80.0),
                        30.0,
                    ),
                    text,
                    placeholder: "2000-6100".into(),
                    target,
                    focused,
                    enabled: fan_writable,
                };
                ManualFanPanel {
                    visual_fan: visual,
                    card,
                    slider,
                    dec_btn,
                    inc_btn,
                    input,
                }
            };
            manual_panels = Some([
                make_manual(0, inner_x),
                make_manual(1, inner_x + col_w + col_gap),
            ]);
            cy += panel_h + 14.0;
            let apply_w = 140.0;
            manual_apply_btn = Some(ButtonItem {
                rect: Rect::new(inner_x + inner_w - apply_w, cy, apply_w, 32.0),
                label: s.fan_manual_apply.into(),
                action: ActionId::ApplyManualFans,
                style: ButtonStyle::Primary,
                enabled: fan_writable,
            });
            cy += 42.0;
        }
        FanModeTab::Curve => {
            let panel_h = 266.0;
            let make_curve = |visual: usize, px: f32| -> CurveFanPanel {
                let card = Rect::new(px, cy, col_w, panel_h);
                let plot = Rect::new(px + 42.0, cy + 36.0, col_w - 58.0, 162.0);
                let btn_y = card.bottom() - 36.0;
                let pts_len = state.curve_for_visual(visual).len();
                let add_btn = ButtonItem {
                    rect: Rect::new(px + 12.0, btn_y, 76.0, 26.0),
                    label: s.fan_curve_add_pt.into(),
                    action: ActionId::CurveAddPoint(visual),
                    style: ButtonStyle::Secondary,
                    enabled: fan_writable && pts_len < 10,
                };
                let del_btn = ButtonItem {
                    rect: Rect::new(add_btn.rect.right() + 6.0, btn_y, 70.0, 26.0),
                    label: s.fan_curve_del_pt.into(),
                    action: ActionId::CurveRemovePoint(visual),
                    style: ButtonStyle::Secondary,
                    enabled: fan_writable && pts_len > 2,
                };
                let reset_w = 84.0;
                let reset_btn = ButtonItem {
                    rect: Rect::new(card.right() - 12.0 - reset_w, btn_y, reset_w, 26.0),
                    label: s.fan_curve_reset.into(),
                    action: ActionId::CurveReset(visual),
                    style: ButtonStyle::Subtle,
                    enabled: fan_writable,
                };
                CurveFanPanel {
                    visual_fan: visual,
                    card,
                    plot,
                    add_btn,
                    del_btn,
                    reset_btn,
                }
            };
            curve_panels = Some([
                make_curve(0, inner_x),
                make_curve(1, inner_x + col_w + col_gap),
            ]);
            cy += panel_h + 14.0;
            let apply_w = 148.0;
            curve_apply_btn = Some(ButtonItem {
                rect: Rect::new(inner_x + inner_w - apply_w, cy, apply_w, 32.0),
                label: s.fan_curve_apply.into(),
                action: ActionId::ApplyCurveFans,
                style: ButtonStyle::Primary,
                enabled: fan_writable,
            });
            cy += 42.0;
        }
    }

    let main_card = Rect::new(card_x, card_y, card_w, cy - card_y);
    y = main_card.bottom();

    (
        FansPageLayout {
            override_banner,
            locked_banner,
            main_card,
            mode_buttons,
            link_btn,
            swap_btn,
            fan_readout_rects,
            manual_panels,
            manual_apply_btn,
            curve_panels,
            curve_apply_btn,
            mode_desc_rect,
        },
        y,
    )
}

fn compute_profiles_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (ProfilesPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    let locked_banner = if !state.has_feature(Feature::Thermal) && !state.has_feature(Feature::Fan)
    {
        let b = feature_locked_banner(Feature::Thermal, lang, card_x, y, card_w);
        y += b.rect.h + 10.0;
        Some(b)
    } else {
        None
    };

    let card_y = y;
    let mut cy = card_y + 56.0;
    let gap = 10.0;
    let col_w = (inner_w - gap) * 0.5;
    let tile_h = 90.0;

    let profiles = state.all_profiles();
    let mut cards = Vec::with_capacity(profiles.len());
    for (idx, profile) in profiles.into_iter().enumerate() {
        let col = idx % 2;
        let row = idx / 2;
        let rx = inner_x + col as f32 * (col_w + gap);
        let ry = cy + row as f32 * (tile_h + gap);
        let rect = Rect::new(rx, ry, col_w, tile_h);

        let builtin = is_builtin_profile(&profile.name);
        let (display_name, description) = match profile.name.to_ascii_lowercase().as_str() {
            "quiet" => (
                s.profile_quiet_name.to_string(),
                s.profile_quiet_desc.to_string(),
            ),
            "balanced" => (
                s.profile_balanced_name.to_string(),
                s.profile_balanced_desc.to_string(),
            ),
            "performance" => (
                s.profile_perf_name.to_string(),
                s.profile_perf_desc.to_string(),
            ),
            "max" => (
                s.profile_max_name.to_string(),
                s.profile_max_desc.to_string(),
            ),
            _ => {
                let fan_str = match &profile.fans {
                    vcontrol_core::control::FanSetting::Auto => s.fan_mode_auto.to_string(),
                    vcontrol_core::control::FanSetting::Max => s.fan_mode_max.to_string(),
                    vcontrol_core::control::FanSetting::Manual { rpm } => {
                        format!("{} / {} RPM", rpm[0], rpm[1])
                    }
                    vcontrol_core::control::FanSetting::Curve { .. } => {
                        s.fan_mode_curve.to_string()
                    }
                };
                let desc = format!(
                    "{} · {} · GPU: {}",
                    i18n::thermal_mode_label(Some(profile.thermal), lang),
                    fan_str,
                    i18n::gpu_power_label(profile.gpu_power, lang)
                );
                (profile.name.clone(), desc)
            }
        };

        let is_active = state
            .active_profile
            .as_deref()
            .is_some_and(|a| a.eq_ignore_ascii_case(&profile.name));

        let apply_w = 82.0;
        let export_w = 78.0;
        let apply_btn = ButtonItem {
            rect: Rect::new(
                rect.right() - 12.0 - apply_w,
                rect.bottom() - 36.0,
                apply_w,
                26.0,
            ),
            label: if is_active {
                s.profile_active.into()
            } else {
                s.profile_apply.into()
            },
            action: ActionId::ApplyProfile(profile.name.clone()),
            style: if is_active {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Primary
            },
            enabled: state.can_apply_profile(&profile),
        };
        let export_btn = ButtonItem {
            rect: Rect::new(
                apply_btn.rect.x - 6.0 - export_w,
                rect.bottom() - 36.0,
                export_w,
                26.0,
            ),
            label: s.profile_export.into(),
            action: ActionId::ExportProfile(profile.name.clone()),
            style: ButtonStyle::Secondary,
            enabled: true,
        };
        let delete_btn = if !builtin {
            Some(ButtonItem {
                rect: Rect::new(export_btn.rect.x - 62.0, rect.bottom() - 36.0, 56.0, 26.0),
                label: s.profile_delete.into(),
                action: ActionId::DeleteProfile(profile.name.clone()),
                style: ButtonStyle::Danger,
                enabled: true,
            })
        } else {
            None
        };

        cards.push(ProfileCardLayout {
            rect,
            display_name,
            description,
            is_builtin: builtin,
            is_active,
            apply_btn,
            export_btn,
            delete_btn,
        });
    }

    let rows = cards.len().div_ceil(2);
    cy += rows as f32 * (tile_h + gap) + 8.0;

    // Save current settings as custom profile + Import from file
    let save_row_y = cy;
    let save_w = 136.0;
    let import_w = 148.0;
    let input_y = save_row_y + 26.0;
    let focused = state.active_input == Some(TextInputTarget::ProfileName);
    let name_text = if focused {
        state.input_buf.clone()
    } else {
        state.profile_name_draft.clone()
    };
    let name_input = TextInputItem {
        rect: Rect::new(inner_x, input_y, (inner_w - save_w - import_w - 20.0).max(160.0), 32.0),
        text: name_text,
        placeholder: s.profile_name_placeholder.into(),
        target: TextInputTarget::ProfileName,
        focused,
        enabled: true,
    };
    let save_btn = ButtonItem {
        rect: Rect::new(name_input.rect.right() + 10.0, input_y, save_w, 32.0),
        label: s.profile_save_btn.into(),
        action: ActionId::SaveProfile,
        style: ButtonStyle::Primary,
        enabled: true,
    };
    let import_btn = ButtonItem {
        rect: Rect::new(save_btn.rect.right() + 10.0, input_y, import_w, 32.0),
        label: s.profile_import.into(),
        action: ActionId::ImportProfile,
        style: ButtonStyle::Secondary,
        enabled: true,
    };

    let profiles_card = Rect::new(card_x, card_y, card_w, (input_y + 46.0) - card_y);
    y = profiles_card.bottom() + 12.0;

    // Auto-switch on AC vs Battery card
    let power_y = y;
    let toggle_w = 110.0;
    let power_toggle_btn = ButtonItem {
        rect: Rect::new(inner_x + inner_w - toggle_w, power_y + 14.0, toggle_w, 30.0),
        label: if state.settings.auto_switch_power {
            s.setting_enabled.into()
        } else {
            s.setting_disabled.into()
        },
        action: ActionId::ToggleAutoSwitchPower,
        style: if state.settings.auto_switch_power {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };

    let sel_y = power_y + 62.0;
    let sel_w = (inner_w - 12.0) * 0.5;
    let ac_profile_btn = ButtonItem {
        rect: Rect::new(inner_x + 156.0, sel_y, (sel_w - 166.0).max(120.0), 30.0),
        label: format!(
            "{} ▾",
            i18n::profile_label(&state.settings.ac_profile_name, lang)
        ),
        action: ActionId::CycleAcProfile,
        style: ButtonStyle::Secondary,
        enabled: state.settings.auto_switch_power,
    };
    let battery_profile_btn = ButtonItem {
        rect: Rect::new(
            inner_x + sel_w + 12.0 + 156.0,
            sel_y,
            (sel_w - 166.0).max(120.0),
            30.0,
        ),
        label: format!(
            "{} ▾",
            i18n::profile_label(&state.settings.battery_profile_name, lang)
        ),
        action: ActionId::CycleBatteryProfile,
        style: ButtonStyle::Secondary,
        enabled: state.settings.auto_switch_power,
    };

    let power_card = Rect::new(card_x, power_y, card_w, 110.0);
    y = power_card.bottom();

    (
        ProfilesPageLayout {
            locked_banner,
            profiles_card,
            cards,
            save_row_y,
            name_input,
            save_btn,
            import_btn,
            power_card,
            power_toggle_btn,
            ac_profile_btn,
            battery_profile_btn,
        },
        y,
    )
}

fn compute_keyboard_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (KeyboardPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    let writable = state.feature_writable(Feature::Keyboard);
    let locked_banner = if !state.has_feature(Feature::Keyboard) {
        let b = feature_locked_banner(Feature::Keyboard, lang, card_x, y, card_w);
        y += b.rect.h + 10.0;
        Some(b)
    } else {
        None
    };

    let card_y = y;
    let mut cy = card_y + 50.0;
    let kb_type = state.settings.keyboard_type;

    // Keyboard hardware type selector row (4-Zone RGB / Single-Zone RGB / Single White)
    let type_w = 142.0;
    let type_x = inner_x + 152.0;
    let type_buttons = [
        ButtonItem {
            rect: Rect::new(type_x, cy, type_w, 28.0),
            label: s.kb_type_four_zone.into(),
            action: ActionId::SetKeyboardType(KeyboardType::FourZoneRgb),
            style: if kb_type == KeyboardType::FourZoneRgb {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(type_x + type_w + 6.0, cy, type_w, 28.0),
            label: s.kb_type_single_rgb.into(),
            action: ActionId::SetKeyboardType(KeyboardType::SingleZoneRgb),
            style: if kb_type == KeyboardType::SingleZoneRgb {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(type_x + (type_w + 6.0) * 2.0, cy, type_w, 28.0),
            label: s.kb_type_single_white.into(),
            action: ActionId::SetKeyboardType(KeyboardType::SingleWhite),
            style: if kb_type == KeyboardType::SingleWhite {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
    ];
    cy += 42.0;

    // Power On/Off + Apply row
    let on_btn = ButtonItem {
        rect: Rect::new(inner_x + 152.0, cy, 80.0, 30.0),
        label: s.kb_on.into(),
        action: ActionId::KeyboardTogglePower(true),
        style: if state.kb_draft.on {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: writable,
    };
    let off_btn = ButtonItem {
        rect: Rect::new(on_btn.rect.right() + 6.0, cy, 80.0, 30.0),
        label: s.kb_off.into(),
        action: ActionId::KeyboardTogglePower(false),
        style: if !state.kb_draft.on {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: writable,
    };
    let apply_w = 158.0;
    let apply_btn = ButtonItem {
        rect: Rect::new(inner_x + inner_w - apply_w, cy, apply_w, 30.0),
        label: s.kb_apply.into(),
        action: ActionId::ApplyKeyboard,
        style: ButtonStyle::Primary,
        enabled: writable,
    };
    cy += 48.0;

    let (all_zones_btn, zone_tiles) = if kb_type == KeyboardType::FourZoneRgb {
        let all_w = 114.0;
        let all_btn = ButtonItem {
            rect: Rect::new(inner_x, cy, all_w, 56.0),
            label: s.kb_all_zones.into(),
            action: ActionId::KeyboardSelectZone(None),
            style: if state.kb_selected_zone.is_none() {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: writable,
        };
        let zones_x = all_btn.rect.right() + 10.0;
        let z_gap = 8.0;
        let z_w = (inner_x + inner_w - zones_x - z_gap * 3.0) / 4.0;
        let mut tiles = Vec::with_capacity(4);
        for i in 0..4 {
            tiles.push(KeyboardZoneTile {
                zone_idx: i,
                rect: Rect::new(zones_x + i as f32 * (z_w + z_gap), cy, z_w, 56.0),
                rgb: state.kb_draft.zones[i],
                selected: state.kb_selected_zone == Some(i) || state.kb_selected_zone.is_none(),
            });
        }
        cy += 74.0;
        (Some(all_btn), tiles)
    } else {
        (None, Vec::new())
    };

    let (rgb_sliders, preview_swatch, single_white_hint_rect, color_swatches, theme_buttons) =
        if kb_type == KeyboardType::SingleWhite {
            let hint_rect = Rect::new(inner_x, cy, inner_w, 48.0);
            cy += 62.0;
            (None, None, Some(hint_rect), Vec::new(), Vec::new())
        } else {
            let rgb = state.kb_active_rgb();
            let swatch_w = 112.0;
            let slider_x = inner_x + 34.0;
            let slider_w = inner_w - swatch_w - 94.0;

            let make_rgb_slider =
                |ry: f32, val: u8, target: SliderTarget, accent: Color| -> SliderItem {
                    let track = Rect::new(slider_x, ry + 8.0, slider_w, 8.0);
                    SliderItem {
                        rect: Rect::new(track.x - 6.0, ry - 2.0, track.w + 12.0, 28.0),
                        track,
                        value_01: val as f32 / 255.0,
                        target,
                        enabled: writable && state.kb_draft.on,
                        accent,
                    }
                };
            let sliders = [
                make_rgb_slider(cy, rgb[0], SliderTarget::KeyboardR, Color::rgb(0xF87171)),
                make_rgb_slider(
                    cy + 34.0,
                    rgb[1],
                    SliderTarget::KeyboardG,
                    Color::rgb(0x34D399),
                ),
                make_rgb_slider(
                    cy + 68.0,
                    rgb[2],
                    SliderTarget::KeyboardB,
                    Color::rgb(0x38BDF8),
                ),
            ];
            let preview = Rect::new(inner_x + inner_w - swatch_w, cy, swatch_w, 92.0);
            cy += 110.0;

            let mut swatches = Vec::with_capacity(KB_COLOR_PRESETS.len());
            let sw_gap = 8.0;
            let sw_w = (inner_w - sw_gap * 7.0) / 8.0;
            for (i, (c_rgb, _)) in KB_COLOR_PRESETS.iter().enumerate() {
                swatches.push(ColorSwatch {
                    index: i,
                    rect: Rect::new(inner_x + i as f32 * (sw_w + sw_gap), cy + 22.0, sw_w, 30.0),
                    rgb: *c_rgb,
                    enabled: writable && state.kb_draft.on,
                });
            }
            cy += 68.0;

            let themes = if kb_type == KeyboardType::FourZoneRgb {
                let mut btns = Vec::with_capacity(KB_THEME_PRESETS.len());
                let th_gap = 8.0;
                let th_w = (inner_w - th_gap * 3.0) / 4.0;
                for (i, (name, _)) in KB_THEME_PRESETS.iter().enumerate() {
                    btns.push(ButtonItem {
                        rect: Rect::new(
                            inner_x + i as f32 * (th_w + th_gap),
                            cy + 22.0,
                            th_w,
                            32.0,
                        ),
                        label: (*name).into(),
                        action: ActionId::KeyboardThemePreset(i),
                        style: ButtonStyle::Secondary,
                        enabled: writable,
                    });
                }
                cy += 70.0;
                btns
            } else {
                Vec::new()
            };

            (Some(sliders), Some(preview), None, swatches, themes)
        };

    let card = Rect::new(card_x, card_y, card_w, cy - card_y);
    y = card.bottom();

    (
        KeyboardPageLayout {
            locked_banner,
            card,
            type_buttons,
            on_btn,
            off_btn,
            apply_btn,
            all_zones_btn,
            zone_tiles,
            rgb_sliders,
            preview_swatch,
            single_white_hint_rect,
            color_swatches,
            theme_buttons,
        },
        y,
    )
}

fn compute_gpu_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (GpuPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    // Live GPU summary strip (4 tiles)
    let gap = 10.0;
    let tile_w = (card_w - gap * 3.0) / 4.0;
    let tiles = vec![
        MetricTile {
            rect: Rect::new(card_x, y, tile_w, 58.0),
            label: s.metric_gpu_temp.into(),
            value: state.format_gpu_temp(),
            accent: false,
            danger: state
                .status
                .as_ref()
                .and_then(|st| st.gpu_temp_c)
                .is_some_and(|t| t >= 84),
        },
        MetricTile {
            rect: Rect::new(card_x + (tile_w + gap), y, tile_w, 58.0),
            label: s.metric_gpu_power.into(),
            value: state.format_gpu_power(),
            accent: false,
            danger: false,
        },
        MetricTile {
            rect: Rect::new(card_x + (tile_w + gap) * 2.0, y, tile_w, 58.0),
            label: "GPU TGP".into(),
            value: i18n::gpu_power_label(state.current_gpu_power(), lang).into(),
            accent: state.current_gpu_power().is_some(),
            danger: false,
        },
        MetricTile {
            rect: Rect::new(card_x + (tile_w + gap) * 3.0, y, tile_w, 58.0),
            label: "MUX".into(),
            value: i18n::mux_label(state.current_mux(), lang).into(),
            accent: state.current_mux().is_some(),
            danger: false,
        },
    ];
    y += 70.0;

    // 1. GPU Power Level Card
    let p_y = y;
    let mut cy = p_y + 52.0;
    let gpu_writable = state.feature_writable(Feature::GpuPower);
    let power_locked_banner = if !state.has_feature(Feature::GpuPower) {
        let b = feature_locked_banner(Feature::GpuPower, lang, inner_x, cy, inner_w);
        cy += b.rect.h + 10.0;
        Some(b)
    } else {
        None
    };

    let opt_w = (inner_w - gap * 2.0) / 3.0;
    let opt_h = 94.0;
    let cur_gpu = state.current_gpu_power();
    let power_options = vec![
        OptionCardItem {
            rect: Rect::new(inner_x, cy, opt_w, opt_h),
            title: s.gpu_base_title.into(),
            desc: s.gpu_base_desc.into(),
            active: cur_gpu == Some(GpuPower::Base),
            enabled: gpu_writable,
            action: ActionId::SetGpuPower(GpuPower::Base),
        },
        OptionCardItem {
            rect: Rect::new(inner_x + opt_w + gap, cy, opt_w, opt_h),
            title: s.gpu_extra_title.into(),
            desc: s.gpu_extra_desc.into(),
            active: cur_gpu == Some(GpuPower::Extra),
            enabled: gpu_writable,
            action: ActionId::SetGpuPower(GpuPower::Extra),
        },
        OptionCardItem {
            rect: Rect::new(inner_x + (opt_w + gap) * 2.0, cy, opt_w, opt_h),
            title: s.gpu_boost_title.into(),
            desc: s.gpu_boost_desc.into(),
            active: cur_gpu == Some(GpuPower::Boost),
            enabled: gpu_writable,
            action: ActionId::SetGpuPower(GpuPower::Boost),
        },
    ];
    cy += opt_h + 16.0;
    let power_card = Rect::new(card_x, p_y, card_w, cy - p_y);
    y = power_card.bottom() + 12.0;

    // 2. MUX Switch Card with prominent reboot warning
    let m_y = y;
    let mut mcy = m_y + 46.0;
    let mux_writable = state.feature_writable(Feature::Mux);
    let mux_locked_banner = if !state.has_feature(Feature::Mux) {
        let b = feature_locked_banner(Feature::Mux, lang, inner_x, mcy, inner_w);
        mcy += b.rect.h + 10.0;
        Some(b)
    } else {
        None
    };

    let mux_warning_rect = Rect::new(inner_x, mcy, inner_w, 36.0);
    mcy += 46.0;

    let mux_w = (inner_w - gap) * 0.5;
    let mux_h = 86.0;
    let cur_mux = state.current_mux();
    let mux_options = vec![
        OptionCardItem {
            rect: Rect::new(inner_x, mcy, mux_w, mux_h),
            title: s.mux_hybrid_title.into(),
            desc: s.mux_hybrid_desc.into(),
            active: cur_mux == Some(MuxMode::Hybrid),
            enabled: mux_writable,
            action: ActionId::RequestMuxMode(MuxMode::Hybrid),
        },
        OptionCardItem {
            rect: Rect::new(inner_x + mux_w + gap, mcy, mux_w, mux_h),
            title: s.mux_discrete_title.into(),
            desc: s.mux_discrete_desc.into(),
            active: cur_mux == Some(MuxMode::Discrete),
            enabled: mux_writable,
            action: ActionId::RequestMuxMode(MuxMode::Discrete),
        },
    ];
    mcy += mux_h + 16.0;
    let mux_card = Rect::new(card_x, m_y, card_w, mcy - m_y);
    y = mux_card.bottom();

    (
        GpuPageLayout {
            tiles,
            power_card,
            power_locked_banner,
            power_options,
            mux_card,
            mux_locked_banner,
            mux_warning_rect,
            mux_options,
        },
        y,
    )
}

fn compute_unbloat_page(
    state: &AppState,
    card_x: f32,
    y: f32,
    card_w: f32,
) -> (UnbloatPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    let unbloat_y = y;
    let unbloat_header_y = unbloat_y + 14.0;
    let rollback_w = if lang == Lang::Tr { 126.0 } else { 112.0 };
    let disable_rec_w = if lang == Lang::Tr { 156.0 } else { 168.0 };
    let act_btn_h = 30.0;

    let rollback_rect = Rect::new(
        card_x + card_w - 16.0 - rollback_w,
        unbloat_header_y,
        rollback_w,
        act_btn_h,
    );
    let disable_rec_rect = Rect::new(
        rollback_rect.x - 8.0 - disable_rec_w,
        unbloat_header_y,
        disable_rec_w,
        act_btn_h,
    );

    let has_recommended_targets = !state.recommended_targets().is_empty();
    let disable_rec_btn = ButtonItem {
        rect: disable_rec_rect,
        label: s.btn_disable_recommended.into(),
        action: ActionId::DisableRecommended,
        style: ButtonStyle::Primary,
        enabled: state.service_available() && !state.busy && has_recommended_targets,
    };
    let rollback_btn = ButtonItem {
        rect: rollback_rect,
        label: s.btn_rollback_all.into(),
        action: ActionId::RollbackAll,
        style: ButtonStyle::Secondary,
        enabled: state.can_rollback_all(),
    };

    let ram_pills_y = unbloat_header_y + 36.0;
    let mut row_y = ram_pills_y + 34.0;
    let row_h = 56.0;
    let row_gap = 6.0;
    let svc_available = state.service_available();

    let mut service_rows = Vec::new();
    for view in state.service_rows() {
        let row_rect = Rect::new(inner_x, row_y, inner_w, row_h);
        let ram_bytes = view.live.as_ref().map(|l| l.ram_bytes).unwrap_or(0);
        let ram_text = if view.live.is_none() {
            "—".into()
        } else if ram_bytes == 0 {
            "0.0 MB".into()
        } else {
            format!("{:.1} MB", crate::state::bytes_to_mb(ram_bytes))
        };

        let btn_w = if lang == Lang::Tr { 126.0 } else { 96.0 };
        let btn_h = 28.0;
        let btn_rect = Rect::new(
            row_rect.right() - 12.0 - btn_w,
            row_rect.y + (row_h - btn_h) * 0.5,
            btn_w,
            btn_h,
        );

        let (btn_label, btn_style, btn_enabled, disable_flag) = if view.can_restore(svc_available) {
            (s.btn_restore, ButtonStyle::Secondary, !state.busy, false)
        } else if view.can_disable(svc_available) {
            (s.btn_disable, ButtonStyle::Danger, !state.busy, true)
        } else {
            (s.btn_unavailable, ButtonStyle::Subtle, false, true)
        };

        service_rows.push(ServiceRowLayout {
            rect: row_rect,
            view: view.clone(),
            ram_text,
            action_btn: ButtonItem {
                rect: btn_rect,
                label: btn_label.into(),
                action: ActionId::ToggleService {
                    name: view.catalog.name.to_string(),
                    disable: disable_flag,
                },
                style: btn_style,
                enabled: btn_enabled,
            },
        });
        row_y += row_h + row_gap;
    }

    let unbloat_h = (row_y + 8.0) - unbloat_y;
    let unbloat_card = Rect::new(card_x, unbloat_y, card_w, unbloat_h);
    let end_y = unbloat_card.bottom();

    (
        UnbloatPageLayout {
            unbloat_card,
            unbloat_header_y,
            ram_pills_y,
            disable_rec_btn,
            rollback_btn,
            service_rows,
        },
        end_y,
    )
}

fn compute_settings_page(
    state: &AppState,
    card_x: f32,
    mut y: f32,
    card_w: f32,
) -> (SettingsPageLayout, f32) {
    let lang = state.lang();
    let s = i18n::strings(lang);
    let inner_x = card_x + 16.0;
    let inner_w = card_w - 32.0;

    // 1. System Tray Card
    let tray_y = y;
    let mut cy = tray_y + 46.0;
    let ctrl_x = inner_x + 250.0;
    let single_btn_w = 132.0;
    let two_btn_w = 152.0;
    let two_temps_w = 186.0;

    let tray_single_btn = ButtonItem {
        rect: Rect::new(ctrl_x, cy, single_btn_w, 30.0),
        label: s.setting_tray_single.into(),
        action: ActionId::SetTrayMode(TrayMode::SingleLogo),
        style: if state.settings.tray_mode == TrayMode::SingleLogo {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    let tray_two_btn = ButtonItem {
        rect: Rect::new(tray_single_btn.rect.right() + 6.0, cy, two_btn_w, 30.0),
        label: s.setting_tray_two.into(),
        action: ActionId::SetTrayMode(TrayMode::TwoFans),
        style: if state.settings.tray_mode == TrayMode::TwoFans {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    let tray_two_temps_btn = ButtonItem {
        rect: Rect::new(tray_two_btn.rect.right() + 6.0, cy, two_temps_w, 30.0),
        label: s.setting_tray_two_temps.into(),
        action: ActionId::SetTrayMode(TrayMode::TwoTemps),
        style: if state.settings.tray_mode == TrayMode::TwoTemps {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    cy += 42.0;

    let (slot1_left_btn, slot1_right_btn, slot2_left_btn, slot2_right_btn) =
        if state.settings.tray_mode == TrayMode::TwoFans {
            let bw = 114.0;
            let s1l = ButtonItem {
                rect: Rect::new(ctrl_x, cy, bw, 28.0),
                label: s.fan_left_title.into(),
                action: ActionId::SetTraySlotFan {
                    slot: 0,
                    visual_fan: 0,
                },
                style: if state.settings.tray_slot1_fan == 0 {
                    ButtonStyle::SegmentActive
                } else {
                    ButtonStyle::Secondary
                },
                enabled: true,
            };
            let s1r = ButtonItem {
                rect: Rect::new(s1l.rect.right() + 6.0, cy, bw, 28.0),
                label: s.fan_right_title.into(),
                action: ActionId::SetTraySlotFan {
                    slot: 0,
                    visual_fan: 1,
                },
                style: if state.settings.tray_slot1_fan == 1 {
                    ButtonStyle::SegmentActive
                } else {
                    ButtonStyle::Secondary
                },
                enabled: true,
            };
            cy += 38.0;
            let s2l = ButtonItem {
                rect: Rect::new(ctrl_x, cy, bw, 28.0),
                label: s.fan_left_title.into(),
                action: ActionId::SetTraySlotFan {
                    slot: 1,
                    visual_fan: 0,
                },
                style: if state.settings.tray_slot2_fan == 0 {
                    ButtonStyle::SegmentActive
                } else {
                    ButtonStyle::Secondary
                },
                enabled: true,
            };
            let s2r = ButtonItem {
                rect: Rect::new(s2l.rect.right() + 6.0, cy, bw, 28.0),
                label: s.fan_right_title.into(),
                action: ActionId::SetTraySlotFan {
                    slot: 1,
                    visual_fan: 1,
                },
                style: if state.settings.tray_slot2_fan == 1 {
                    ButtonStyle::SegmentActive
                } else {
                    ButtonStyle::Secondary
                },
                enabled: true,
            };
            cy += 40.0;
            (Some(s1l), Some(s1r), Some(s2l), Some(s2r))
        } else {
            (None, None, None, None)
        };

    let tbw = 92.0;
    let tray_temp_btns = [
        ButtonItem {
            rect: Rect::new(ctrl_x, cy, tbw, 28.0),
            label: s.setting_tray_temp_off.into(),
            action: ActionId::SetTrayTempDisplay(TrayTempDisplay::Off),
            style: if state.settings.tray_temp_display == TrayTempDisplay::Off {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(ctrl_x + tbw + 6.0, cy, tbw, 28.0),
            label: s.setting_tray_temp_cpu.into(),
            action: ActionId::SetTrayTempDisplay(TrayTempDisplay::Cpu),
            style: if state.settings.tray_temp_display == TrayTempDisplay::Cpu {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(ctrl_x + (tbw + 6.0) * 2.0, cy, tbw, 28.0),
            label: s.setting_tray_temp_gpu.into(),
            action: ActionId::SetTrayTempDisplay(TrayTempDisplay::Gpu),
            style: if state.settings.tray_temp_display == TrayTempDisplay::Gpu {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
    ];
    cy += 40.0;

    let swap_fans_btn = ButtonItem {
        rect: Rect::new(ctrl_x, cy, 114.0, 28.0),
        label: if state.settings.swap_fans {
            s.setting_enabled.into()
        } else {
            s.setting_disabled.into()
        },
        action: ActionId::ToggleSwapFans,
        style: if state.settings.swap_fans {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    cy += 42.0;

    let preview_box = Rect::new(inner_x, cy, inner_w, 64.0);
    cy += 78.0;
    let tray_card = Rect::new(card_x, tray_y, card_w, cy - tray_y);
    y = tray_card.bottom() + 12.0;

    // 2. General Settings Card
    let gen_y = y;
    let mut gcy = gen_y + 46.0;
    let cols = 4usize;
    let step = ((inner_w - 250.0) / cols as f32).min(126.0);
    let languages = Lang::ALL.map(|l| {
        let idx = l as usize;
        let row = idx / cols;
        let col = idx % cols;
        ButtonItem {
            rect: Rect::new(
                ctrl_x + col as f32 * step,
                gcy + row as f32 * 34.0,
                step - 4.0,
                28.0,
            ),
            label: l.name().into(),
            action: ActionId::Language(l),
            style: if lang == l {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        }
    });
    let lang_rows = i18n::LANG_COUNT.div_ceil(cols);
    gcy += lang_rows as f32 * 34.0 + 10.0;

    let startup_btn = ButtonItem {
        rect: Rect::new(ctrl_x, gcy, 114.0, 28.0),
        label: if state.start_with_windows {
            s.setting_enabled.into()
        } else {
            s.setting_disabled.into()
        },
        action: ActionId::ToggleStartWithWindows,
        style: if state.start_with_windows {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    gcy += 42.0;

    let start_min_btn = ButtonItem {
        rect: Rect::new(ctrl_x, gcy, 114.0, 28.0),
        label: if state.settings.start_minimized {
            s.setting_enabled.into()
        } else {
            s.setting_disabled.into()
        },
        action: ActionId::ToggleStartMinimized,
        style: if state.settings.start_minimized {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    gcy += 40.0;

    let close_tray_btn = ButtonItem {
        rect: Rect::new(ctrl_x, gcy, 152.0, 28.0),
        label: s.setting_close_tray.into(),
        action: ActionId::SetMinimizeOnClose(true),
        style: if state.settings.minimize_to_tray_on_close {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    let close_exit_btn = ButtonItem {
        rect: Rect::new(close_tray_btn.rect.right() + 6.0, gcy, 152.0, 28.0),
        label: s.setting_close_exit.into(),
        action: ActionId::SetMinimizeOnClose(false),
        style: if !state.settings.minimize_to_tray_on_close {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    gcy += 42.0;

    // OMEN Key custom action row
    let omen_w = 152.0;
    let omen_act = state.settings.omen_key_action;
    let omen_action_btns = [
        ButtonItem {
            rect: Rect::new(ctrl_x, gcy, omen_w, 28.0),
            label: s.setting_omen_toggle.into(),
            action: ActionId::SetOmenKeyAction(OmenKeyAction::ToggleWindow),
            style: if omen_act == OmenKeyAction::ToggleWindow {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(ctrl_x + omen_w + 6.0, gcy, omen_w, 28.0),
            label: s.setting_omen_cycle.into(),
            action: ActionId::SetOmenKeyAction(OmenKeyAction::CycleProfile),
            style: if omen_act == OmenKeyAction::CycleProfile {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
        ButtonItem {
            rect: Rect::new(ctrl_x + (omen_w + 6.0) * 2.0, gcy, omen_w + 16.0, 28.0),
            label: s.setting_omen_custom.into(),
            action: ActionId::SetOmenKeyAction(OmenKeyAction::LaunchCustom),
            style: if omen_act == OmenKeyAction::LaunchCustom {
                ButtonStyle::SegmentActive
            } else {
                ButtonStyle::Secondary
            },
            enabled: true,
        },
    ];
    gcy += 38.0;

    let (omen_target_input, omen_browse_btn) = if omen_act == OmenKeyAction::LaunchCustom {
        let browse_w = 96.0;
        let avail_w = (inner_x + inner_w - ctrl_x - browse_w - 8.0).max(200.0);
        let focused = state.active_input == Some(TextInputTarget::OmenKeyTarget);
        let text = if focused {
            state.input_buf.clone()
        } else {
            state.settings.omen_key_target.clone()
        };
        let inp = TextInputItem {
            rect: Rect::new(ctrl_x, gcy, avail_w, 30.0),
            text,
            placeholder: s.setting_omen_target_placeholder.into(),
            target: TextInputTarget::OmenKeyTarget,
            focused,
            enabled: true,
        };
        let browse = ButtonItem {
            rect: Rect::new(inp.rect.right() + 8.0, gcy, browse_w, 30.0),
            label: s.btn_browse.into(),
            action: ActionId::BrowseOmenTarget,
            style: ButtonStyle::Secondary,
            enabled: true,
        };
        gcy += 42.0;
        (Some(inp), Some(browse))
    } else {
        (None, None)
    };

    gcy += 6.0;
    let general_card = Rect::new(card_x, gen_y, card_w, gcy - gen_y);
    y = general_card.bottom() + 12.0;

    // 3. About, Boards & Updates card
    let ac_y = y;
    let update_auto_btn = ButtonItem {
        rect: Rect::new(ctrl_x, ac_y + 76.0, 114.0, 28.0),
        label: if state.settings.check_updates_on_start {
            s.setting_enabled.into()
        } else {
            s.setting_disabled.into()
        },
        action: ActionId::ToggleCheckUpdatesOnStart,
        style: if state.settings.check_updates_on_start {
            ButtonStyle::SegmentActive
        } else {
            ButtonStyle::Secondary
        },
        enabled: true,
    };
    let check_updates_btn = ButtonItem {
        rect: Rect::new(inner_x, ac_y + 114.0, 190.0, 30.0),
        label: s.btn_check_updates.into(),
        action: ActionId::CheckUpdatesNow,
        style: ButtonStyle::Secondary,
        enabled: !matches!(state.update_state, crate::update::UpdateState::Checking),
    };
    let open_release_btn =
        if matches!(state.update_state, crate::update::UpdateState::Available { .. }) {
            Some(ButtonItem {
                rect: Rect::new(check_updates_btn.rect.right() + 10.0, ac_y + 114.0, 152.0, 30.0),
                label: s.btn_open_release.into(),
                action: ActionId::OpenReleaseUrl,
                style: ButtonStyle::Primary,
                enabled: true,
            })
        } else {
            None
        };
    let about_card = Rect::new(card_x, ac_y, card_w, 158.0);
    y = about_card.bottom();

    (
        SettingsPageLayout {
            tray_card,
            tray_single_btn,
            tray_two_btn,
            tray_two_temps_btn,
            slot1_left_btn,
            slot1_right_btn,
            slot2_left_btn,
            slot2_right_btn,
            tray_temp_btns,
            swap_fans_btn,
            preview_box,
            general_card,
            languages,
            startup_btn,
            start_min_btn,
            close_tray_btn,
            close_exit_btn,
            omen_action_btns,
            omen_target_input,
            omen_browse_btn,
            about_card,
            update_auto_btn,
            check_updates_btn,
            open_release_btn,
        },
        y,
    )
}

fn compute_modal(state: &AppState, w: f32, h: f32) -> Option<ModalLayout> {
    let lang = state.lang();
    let s = i18n::strings(lang);
    match &state.modal {
        ModalState::None => None,
        ModalState::ConfirmDisableRecommended => {
            let targets = state.recommended_targets();
            let mw = 480.0f32.min(w - 48.0);
            let list_h = (targets.len().max(1) as f32) * 26.0;
            let mh = 212.0 + list_h;
            let card = Rect::new((w - mw) * 0.5, (h - mh) * 0.5, mw, mh);
            let confirm_w = if lang == Lang::Tr { 148.0 } else { 154.0 };
            let btn_y = card.bottom() - 50.0;
            let confirm_btn = ButtonItem {
                rect: Rect::new(card.right() - 18.0 - confirm_w, btn_y, confirm_w, 32.0),
                label: s.modal_confirm.into(),
                action: ActionId::ModalConfirm,
                style: ButtonStyle::Primary,
                enabled: !targets.is_empty() && !state.busy,
            };
            let cancel_btn = ButtonItem {
                rect: Rect::new(confirm_btn.rect.x - 106.0, btn_y, 96.0, 32.0),
                label: s.modal_cancel.into(),
                action: ActionId::ModalCancel,
                style: ButtonStyle::Secondary,
                enabled: true,
            };
            Some(ModalLayout {
                card,
                title: s.modal_title.into(),
                body: s.modal_body.into(),
                items: targets,
                note: Some(s.modal_snapshot_note.into()),
                is_danger_accent: false,
                cancel_btn,
                confirm_btn,
            })
        }
        ModalState::ConfirmMuxSwitch(mode) => {
            let mw = 480.0f32.min(w - 48.0);
            let mh = 216.0;
            let card = Rect::new((w - mw) * 0.5, (h - mh) * 0.5, mw, mh);
            let confirm_w = 152.0;
            let btn_y = card.bottom() - 50.0;
            let confirm_btn = ButtonItem {
                rect: Rect::new(card.right() - 18.0 - confirm_w, btn_y, confirm_w, 32.0),
                label: s.mux_modal_confirm.into(),
                action: ActionId::ModalConfirm,
                style: ButtonStyle::Primary,
                enabled: !state.busy,
            };
            let cancel_btn = ButtonItem {
                rect: Rect::new(confirm_btn.rect.x - 106.0, btn_y, 96.0, 32.0),
                label: s.modal_cancel.into(),
                action: ActionId::ModalCancel,
                style: ButtonStyle::Secondary,
                enabled: true,
            };
            Some(ModalLayout {
                card,
                title: s.mux_modal_title.into(),
                body: s.mux_modal_body.into(),
                items: vec![format!("MUX → {}", i18n::mux_label(Some(*mode), lang))],
                note: Some(s.mux_reboot_warning.into()),
                is_danger_accent: true,
                cancel_btn,
                confirm_btn,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::DemoBackend;
    use crate::settings::UiSettings;

    #[test]
    fn all_languages_and_header_actions() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        state.update_status(DemoBackend::new().status());
        for lang in Lang::ALL {
            state.settings.lang = lang;
            let json = serde_json::to_string(&state.settings).unwrap();
            assert_eq!(
                serde_json::from_str::<UiSettings>(&json).unwrap().lang,
                lang
            );
            for page in Page::ALL {
                state.page = page;
                let layout = UiLayout::compute(&state, 980., 740.);
                assert_eq!(
                    layout.hit_test(&state, layout.lang_btn.rect.x + 5., layout.lang_btn.rect.y + 5.),
                    Some(ActionId::OpenLanguageMenu)
                );
                if let PageLayout::Settings(ref p) = layout.page {
                    state.scroll_y = p.general_card.y.max(0.0);
                    let scrolled = UiLayout::compute(&state, 980., 740.);
                    if let PageLayout::Settings(ref sp) = scrolled.page {
                        for (btn, target) in sp.languages.iter().zip(Lang::ALL) {
                            let wy = btn.rect.y + scrolled.content_viewport.y - scrolled.scroll_y + 5.0;
                            assert_eq!(
                                scrolled.hit_test(&state, btn.rect.x + 5., wy),
                                Some(ActionId::Language(target))
                            );
                        }
                    }
                    state.scroll_y = 0.0;
                }
            }
        }
    }
    #[test]
    fn all_nine_pages_compute_cleanly_and_hit_test_tabs() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        state.update_status(DemoBackend::new().status());

        for page in Page::ALL {
            state.page = page;
            let layout = UiLayout::compute(&state, 980.0, 740.0);
            assert_eq!(layout.tabs.len(), 9);
            assert!(layout.content_height > 100.0);

            // Mandatory footer buttons always clickable
            let bmc = layout.bmc_btn.rect;
            assert_eq!(
                layout.hit_test(&state, bmc.x + 5.0, bmc.y + 5.0),
                Some(ActionId::BuyMeACoffee)
            );
            let gh = layout.github_btn.rect;
            assert_eq!(
                layout.hit_test(&state, gh.x + 5.0, gh.y + 5.0),
                Some(ActionId::GitHubFeedback)
            );
        }

        // Verify Lab section headers and 29 buttons never overlap each other or exceed card bounds
        state.page = Page::Lab;
        let lab_layout = UiLayout::compute(&state, 980.0, 740.0);
        if let PageLayout::Lab(buttons, card, section_ys) = &lab_layout.page {
            assert_eq!(buttons.len(), 29);
            for (i, a) in buttons.iter().enumerate() {
                assert!(a.rect.y >= card.y && a.rect.bottom() <= card.bottom());
                for &sy in section_ys {
                    let header_top = card.y + sy;
                    let header_bot = header_top + 24.0;
                    let overlaps_header = a.rect.y < header_bot && a.rect.bottom() > header_top;
                    assert!(
                        !overlaps_header,
                        "Lab button '{}' overlaps section header at y={}",
                        a.label, header_top
                    );
                }
                for b in &buttons[i + 1..] {
                    let overlaps = a.rect.x < b.rect.right()
                        && a.rect.right() > b.rect.x
                        && a.rect.y < b.rect.bottom()
                        && a.rect.bottom() > b.rect.y;
                    assert!(
                        !overlaps,
                        "Lab buttons '{}' and '{}' overlap",
                        a.label, b.label
                    );
                }
            }
        } else {
            panic!("expected PageLayout::Lab");
        }
    }

    #[test]
    fn locked_features_disable_controls_with_verify_hint() {
        let mut state = AppState::new(true, UiSettings::default(), false);
        let mut demo = DemoBackend::new();
        demo.set_locked_simulation(true);
        state.update_status(demo.status());

        state.page = Page::Status;
        let st_layout = UiLayout::compute(&state, 980.0, 740.0);
        if let PageLayout::Status(p) = &st_layout.page {
            assert!(p.mode_locked);
            assert!(p.mode_note_text.contains("vcontrol-service.exe verify"));
            assert!(p.mode_buttons.iter().all(|b| !b.enabled));
        } else {
            panic!("expected status page");
        }

        state.page = Page::Keyboard;
        let kb_layout = UiLayout::compute(&state, 980.0, 740.0);
        if let PageLayout::Keyboard(p) = &kb_layout.page {
            assert!(p
                .locked_banner
                .as_ref()
                .unwrap()
                .body
                .contains("vcontrol-service.exe verify"));
            assert!(!p.apply_btn.enabled);
        } else {
            panic!("expected keyboard page");
        }
    }
}
