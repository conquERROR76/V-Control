//! Win32 main window, message loop, software/GDI renderer integration,
//! multi-icon tray, mouse-capture dragging, keyboard entry, and AC/battery switching.

use std::ffi::c_void;
use vcontrol_core::control::{FanSetting, Feature, MAX_MANUAL_RPM, MIN_MANUAL_RPM};
use vcontrol_core::protocol::{Request, ThermalMode};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ValidateRect, HBRUSH, PAINTSTRUCT,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DOWN,
    VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW,
    TranslateMessage, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HICON, ICON_BIG,
    ICON_SMALL, IDC_ARROW, IDC_HAND, MINMAXINFO, MSG, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_HIDE, SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CHAR,
    WM_CLOSE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETCURSOR, WM_SETICON, WM_SIZE,
    WM_TIMER, WNDCLASSEXW, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};

use crate::i18n::{self, Lang};
use crate::icon;
use crate::ipc::{ActionTag, IpcClient, IpcCommand, IpcEvent, WM_APP_IPC_EVENT};
use crate::layout::{ActionId, HitResult, UiLayout, KB_COLOR_PRESETS, KB_THEME_PRESETS};
use crate::omen_key::{OmenKeyListener, WM_APP_OMEN_TOGGLE};
use crate::render::{PaintTarget, Renderer};
use crate::settings::{TrayMode, TrayTempDisplay, UiSettings};
use crate::state::{
    build_report_issue_url, bytes_to_mb, AppState, ConnectionState, FanModeTab, ModalState, Page,
    SliderTarget, TextInputTarget, ToastKey, ToastKind,
};
use crate::theme;
use crate::tray::{
    TrayManager, TRAY_CMD_FAN_3000, TRAY_CMD_FAN_4000, TRAY_CMD_FAN_5000, TRAY_CMD_FAN_AUTO,
    TRAY_CMD_FAN_MAX, TRAY_CMD_OPEN, TRAY_CMD_PROFILE_BASE, TRAY_CMD_PROFILE_MAX, TRAY_CMD_QUIT,
    WM_APP_TRAY_SLOT1, WM_APP_TRAY_SLOT2, WM_APP_TRAY_TEMP,
};
use crate::win_util::{
    self, to_wide_null, PowerSource, WINDOW_CLASS_NAME, WINDOW_CLASS_NAME_DEMO,
    WM_APP_SHUTDOWN_ALL, WM_APP_WAKE_INSTANCE,
};

const DEFAULT_LOGICAL_W: f32 = 980.0;
const DEFAULT_LOGICAL_H: f32 = 740.0;
const MIN_LOGICAL_W: f32 = 820.0;
const MIN_LOGICAL_H: f32 = 560.0;

const TIMER_POLL_ID: usize = 1;
const POLL_VISIBLE_MS: u32 = 2_000;
const POLL_TRAY_MS: u32 = 3_000;
const WM_MOUSELEAVE: u32 = 0x02A3;
const PBT_APMPOWERSTATUSCHANGE: usize = 0x000A;

pub struct LaunchConfig {
    pub shutdown: bool,
    pub demo_mode: bool,
    pub start_minimized: bool,
    pub initial_lang: Option<Lang>,
    pub initial_page: Option<Page>,
    pub initial_tray_mode: Option<TrayMode>,
    pub initial_tray_temp: Option<TrayTempDisplay>,
    pub initial_fan_tab: Option<FanModeTab>,
    pub demo_override: bool,
    pub demo_locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragState {
    None,
    Slider(SliderTarget),
    CurvePoint { visual_fan: usize, point_idx: usize },
}

struct AppWindow {
    taskbar_created: u32,
    shutting_down: bool,
    recorder: crate::analysis::Recorder,
    tools: crate::power_tools::Tools,
    automation: crate::lab::Automation,
    pending_profile: Option<String>,
    hwnd: HWND,
    dpi: f32,
    client_px_w: u32,
    client_px_h: u32,
    visible: bool,
    tracking_mouse: bool,
    hovered: Option<ActionId>,
    hover_interactive: bool,
    drag: DragState,
    last_ac_state: Option<bool>,

    state: AppState,
    renderer: Renderer,
    ipc: IpcClient,
    omen_listener: Option<OmenKeyListener>,
    tray: Option<TrayManager>,
    icon_big: Option<HICON>,
    icon_small: Option<HICON>,
    update_rx: Option<std::sync::mpsc::Receiver<crate::update::UpdateState>>,
}

#[path = "lab_actions.rs"]
mod lab_actions;
impl AppWindow {
    fn logical_size(&self) -> (f32, f32) {
        let scale = (self.dpi / 96.0).max(1.0);
        (
            self.client_px_w as f32 / scale,
            self.client_px_h as f32 / scale,
        )
    }

    fn current_layout(&self) -> UiLayout {
        let (lw, lh) = self.logical_size();
        UiLayout::compute(&self.state, lw, lh)
    }

    fn invalidate(&self) {
        if self.visible {
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    fn window_title(&self) -> &'static str {
        let s = i18n::strings(self.state.lang());
        if self.state.demo_mode {
            s.window_title_demo
        } else {
            s.window_title
        }
    }

    fn persist_settings(&self) {
        if !self.state.demo_mode {
            let _ = self.state.settings.save();
        }
    }

    fn start_update_check(&mut self) {
        if matches!(
            self.state.update_state,
            crate::update::UpdateState::Checking
        ) {
            return;
        }
        self.state.update_state = crate::update::UpdateState::Checking;
        self.update_rx = Some(crate::update::spawn_check());
        self.invalidate();
    }

    fn poll_update_check(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        if let Ok(next) = rx.try_recv() {
            if let crate::update::UpdateState::Available { ref latest, .. } = next {
                let s = i18n::strings(self.state.lang());
                let body = format!("{}: v{latest}", s.update_available);
                if let Some(tray) = &mut self.tray {
                    tray.show_notification(s.update_notify_title, &body);
                }
                self.state.set_toast_raw(ToastKind::Info, body);
            }
            self.state.update_state = next;
            self.update_rx = None;
            self.invalidate();
        }
    }

    fn refresh_jump_list(&self) {
        if !self.state.demo_mode {
            let label = i18n::strings(self.state.lang()).tray_quit;
            if let Err(e) = crate::jump_list::register(label) {
                eprintln!("Jump List: {e}");
            }
        }
    }

    fn sync_titles_and_tray(&mut self) {
        let title = self.window_title();
        let wide = to_wide_null(title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(wide.as_ptr()));
        }
        if let Some(tray) = &mut self.tray {
            tray.sync(&self.state, title);
        }
    }

    fn show_from_tray(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.visible = true;
        self.update_poll_timer();
        // A responsive service pipe does not imply a healthy watchdog.
        self.ensure_service_running();
        self.invalidate();
    }

    fn open_fans_for_visual(&mut self, visual_fan: usize) {
        self.state.page = Page::Fans;
        self.state.focused_fan = Some(visual_fan.min(1));
        self.state.scroll_y = 0.0;
        self.show_from_tray();
    }

    fn hide_to_tray(&mut self) {
        if self.state.hall.active == Some(crate::hall::Mode::Cpu) {
            self.state.hall.stop();
        }
        self.visible = false;
        self.hovered = None;
        self.hover_interactive = false;
        self.drag = DragState::None;
        self.state.active_input = None;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.update_poll_timer();
        // Release software backbuffer & GDI fonts and trim working set for tiny tray footprint.
        self.renderer.drop_render_target();
        win_util::trim_working_set();
    }

    fn toggle_visibility(&mut self) {
        if self.visible {
            self.hide_to_tray();
        } else {
            self.show_from_tray();
        }
    }

    fn update_poll_timer(&self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_POLL_ID);
            if self.visible {
                let _ = SetTimer(self.hwnd, TIMER_POLL_ID, POLL_VISIBLE_MS, None);
            } else if !self.state.demo_mode || TrayManager::needs_background_poll(&self.state) {
                let _ = SetTimer(self.hwnd, TIMER_POLL_ID, POLL_TRAY_MS, None);
            }
        }
    }

    fn refresh_power_source(&mut self, allow_autoswitch: bool) {
        let pwr = win_util::query_power_source();
        self.state.power_source = pwr;
        let is_ac = match pwr {
            PowerSource::Ac => Some(true),
            PowerSource::Battery(_) => Some(false),
            PowerSource::Unknown => None,
        };
        if allow_autoswitch
            && self.automation.last.is_none()
            && self.state.hall.active.is_none()
            && self.state.settings.auto_switch_power
            && is_ac.is_some()
            && self.last_ac_state.is_some()
            && is_ac != self.last_ac_state
        {
            let target_name = if is_ac == Some(true) {
                self.state.settings.ac_profile_name.clone()
            } else {
                self.state.settings.battery_profile_name.clone()
            };
            self.apply_profile_by_name(&target_name);
        }
        if is_ac.is_some() && (!allow_autoswitch || self.state.is_service_and_telemetry_ready()) {
            self.last_ac_state = is_ac;
        }
    }

    fn handle_paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        unsafe {
            let _ = BeginPaint(self.hwnd, &mut ps);
        }
        if self.visible && self.client_px_w > 0 && self.client_px_h > 0 {
            self.state.process_ram_mb = bytes_to_mb(win_util::working_set_bytes());
            let layout = self.current_layout();
            self.state.scroll_y = layout.scroll_y;
            let _ = self.renderer.paint(
                PaintTarget {
                    hwnd: self.hwnd,
                    pixel_w: self.client_px_w,
                    pixel_h: self.client_px_h,
                    dpi: self.dpi,
                },
                &self.state,
                &layout,
                self.hovered.as_ref(),
            );
        }
        unsafe {
            let _ = EndPaint(self.hwnd, &ps);
            let _ = ValidateRect(self.hwnd, None);
        }
    }

    fn handle_mouse_down(&mut self, px_dip: f32, py_dip: f32) {
        let layout = self.current_layout();
        match layout.hit_test_detailed(&self.state, px_dip, py_dip) {
            Some(HitResult::Slider(target, val01)) => {
                self.commit_active_input(false);
                self.drag = DragState::Slider(target);
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.apply_slider_value(target, val01);
                self.invalidate();
            }
            Some(HitResult::CurvePoint {
                visual_fan,
                point_idx,
            }) => {
                self.commit_active_input(false);
                self.state
                    .set_selected_curve_idx_for_visual(visual_fan, point_idx);
                self.drag = DragState::CurvePoint {
                    visual_fan,
                    point_idx,
                };
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.invalidate();
            }
            Some(HitResult::Action(ActionId::FocusInput(_))) => {}
            _ => {
                if self.state.active_input.is_some() {
                    self.commit_active_input(true);
                    self.invalidate();
                }
            }
        }
    }

    fn handle_mouse_move(&mut self, px_dip: f32, py_dip: f32) {
        let layout = self.current_layout();
        match self.drag {
            DragState::Slider(target) => {
                if let Some(track) = layout.slider_track(target) {
                    let val01 = ((px_dip - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
                    self.apply_slider_value(target, val01);
                    self.invalidate();
                }
                return;
            }
            DragState::CurvePoint {
                visual_fan,
                point_idx,
            } => {
                if let Some(panel) = layout.curve_panel(visual_fan) {
                    let cy = py_dip - layout.content_viewport.y + layout.scroll_y;
                    let (temp_c, rpm) = panel.dip_to_point(px_dip, cy);
                    self.state
                        .move_curve_point(visual_fan, point_idx, temp_c, rpm);
                    self.invalidate();
                }
                return;
            }
            DragState::None => {}
        }

        let hit = layout.hit_test_detailed(&self.state, px_dip, py_dip);
        let next_interactive = hit.is_some();
        let next_hover = match hit {
            Some(HitResult::Action(a)) => Some(a),
            _ => None,
        };
        if next_hover != self.hovered || next_interactive != self.hover_interactive {
            self.hovered = next_hover;
            self.hover_interactive = next_interactive;
            self.invalidate();
        }
    }

    fn handle_mouse_up(&mut self, px_dip: f32, py_dip: f32) {
        if self.drag != DragState::None {
            self.drag = DragState::None;
            unsafe {
                let _ = ReleaseCapture();
            }
            self.invalidate();
            return;
        }
        let layout = self.current_layout();
        if let Some(action) = layout.hit_test(&self.state, px_dip, py_dip) {
            self.dispatch_action(action);
        }
    }

    fn apply_slider_value(&mut self, target: SliderTarget, val01: f32) {
        match target {
            SliderTarget::FanManual(visual) => {
                let raw = MIN_MANUAL_RPM as f32
                    + val01.clamp(0.0, 1.0) * (MAX_MANUAL_RPM - MIN_MANUAL_RPM) as f32;
                let snapped =
                    ((raw / 100.0).round() as u32 * 100).clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM);
                self.state.set_manual_rpm_for_visual(visual, snapped);
            }
            SliderTarget::KeyboardR => {
                self.state
                    .kb_set_channel(0, (val01.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            SliderTarget::KeyboardG => {
                self.state
                    .kb_set_channel(1, (val01.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            SliderTarget::KeyboardB => {
                self.state
                    .kb_set_channel(2, (val01.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }

    fn commit_active_input(&mut self, apply_action: bool) {
        let Some(target) = self.state.active_input.take() else {
            return;
        };
        let buf = std::mem::take(&mut self.state.input_buf);
        match target {
            TextInputTarget::FanRpm(visual) => {
                if let Ok(val) = buf.trim().parse::<u32>() {
                    if (MIN_MANUAL_RPM..=MAX_MANUAL_RPM).contains(&val) {
                        self.state.set_manual_rpm_for_visual(visual, val);
                        if apply_action && self.state.feature_writable(Feature::Fan) {
                            self.send_manual_fans();
                        }
                    } else if apply_action {
                        self.state
                            .set_toast_key(ToastKind::Warning, ToastKey::InvalidRpm);
                    }
                }
            }
            TextInputTarget::ProfileName => {
                self.state.profile_name_draft = buf;
                if apply_action && !self.state.profile_name_draft.trim().is_empty() {
                    let name = self.state.profile_name_draft.clone();
                    match self.state.save_current_as_profile(&name) {
                        Ok(_) => {
                            self.persist_settings();
                            self.state
                                .set_toast_key(ToastKind::Success, ToastKey::ProfileSaved);
                        }
                        Err(key) => {
                            self.state.set_toast_key(ToastKind::Warning, key);
                        }
                    }
                }
            }
            TextInputTarget::OmenKeyTarget => {
                self.state.settings.omen_key_target = buf.trim().to_string();
                self.persist_settings();
            }
        }
    }

    fn handle_char(&mut self, ch: char) {
        let Some(target) = self.state.active_input else {
            return;
        };
        if ch.is_control() {
            return;
        }
        match target {
            TextInputTarget::FanRpm(_) => {
                if ch.is_ascii_digit() && self.state.input_buf.len() < 4 {
                    self.state.input_buf.push(ch);
                    self.invalidate();
                }
            }
            TextInputTarget::ProfileName => {
                if self.state.input_buf.chars().count() < 28 {
                    self.state.input_buf.push(ch);
                    self.invalidate();
                }
            }
            TextInputTarget::OmenKeyTarget => {
                if self.state.input_buf.chars().count() < 512 {
                    self.state.input_buf.push(ch);
                    self.invalidate();
                }
            }
        }
    }

    fn send_fans(&mut self, setting: FanSetting) {
        let allowed = match setting {
            FanSetting::Auto | FanSetting::Max => {
                self.state.feature_writable(Feature::Fan)
                    || self.state.feature_writable(Feature::Thermal)
            }
            FanSetting::Manual { .. } | FanSetting::Curve { .. } => {
                self.state.feature_writable(Feature::Fan)
            }
        };
        if !allowed {
            return;
        }
        if let Err(msg) = setting.validate() {
            self.state.set_toast_raw(ToastKind::Error, msg);
            self.invalidate();
            return;
        }
        self.state.busy = true;
        self.ipc.send(IpcCommand::RunAction {
            tag: ActionTag::SetFans,
            request: Request::SetFans { setting },
        });
        self.invalidate();
    }

    fn send_manual_fans(&mut self) {
        let rpm = self.state.manual_rpm;
        self.send_fans(FanSetting::Manual { rpm });
    }

    fn apply_profile_by_name(&mut self, name: &str) {
        let Some(profile) = self.state.find_profile(name) else {
            return;
        };
        if !self.state.can_apply_profile(&profile) {
            return;
        }
        self.pending_profile = Some(profile.name.clone());
        self.state.busy = true;
        self.state.fans_synced = false;
        self.ipc.send(IpcCommand::RunAction {
            tag: ActionTag::ApplyProfile,
            request: Request::ApplyProfile { profile },
        });
        self.invalidate();
    }

    fn dispatch_action(&mut self, action: ActionId) {
        match action {
            ActionId::Lab(id) => self.lab_action(id),
            ActionId::HallChrome => {
                if self.state.hall.active.is_none() {
                    self.dispatch_action(ActionId::Hall(crate::hall::Mode::Observe));
                    if self.state.hall.active.is_some() {
                        self.state.hall.chrome(self.state.lang());
                    }
                }
            }
            ActionId::HallFolder => {
                if let Some(path) = crate::hall::folder() {
                    if path.is_dir() {
                        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
                    }
                }
            }
            ActionId::Hall(mode) => {
                if self.state.hall.active.is_some() {
                    self.state.hall.stop();
                } else if unsafe { SetTimer(self.hwnd, 52, 500, None) } != 0 {
                    self.state.hall.start(mode);
                }
                self.invalidate();
            }
            ActionId::SelectPage(page) => {
                self.commit_active_input(false);
                if self.state.page != page {
                    self.state.page = page;
                    self.state.scroll_y = 0.0;
                    if page != Page::Fans {
                        self.state.focused_fan = None;
                    }
                    self.invalidate();
                }
            }
            ActionId::Language(lang) => {
                if self.state.settings.lang != lang {
                    self.state.settings.lang = lang;
                    self.persist_settings();
                    self.refresh_jump_list();
                    self.sync_titles_and_tray();
                    self.invalidate();
                }
            }
            ActionId::OpenLanguageMenu => {
                use windows::Win32::Foundation::POINT;
                use windows::Win32::UI::WindowsAndMessaging::{
                    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, TrackPopupMenu,
                    MF_CHECKED, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN,
                };
                unsafe {
                    if let Ok(menu) = CreatePopupMenu() {
                        for (idx, l) in Lang::ALL.iter().enumerate() {
                            let label = to_wide_null(&format!("{} ({})", l.name(), l.code()));
                            let flags = if *l == self.state.settings.lang {
                                MF_STRING | MF_CHECKED
                            } else {
                                MF_STRING
                            };
                            let _ = AppendMenuW(menu, flags, idx + 1, PCWSTR(label.as_ptr()));
                        }
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(self.hwnd);
                        let cmd = TrackPopupMenu(
                            menu,
                            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
                            pt.x,
                            pt.y,
                            0,
                            self.hwnd,
                            None,
                        );
                        let _ = DestroyMenu(menu);
                        if cmd.0 > 0 {
                            let idx = (cmd.0 as usize).saturating_sub(1);
                            if let Some(&lang) = Lang::ALL.get(idx) {
                                self.dispatch_action(ActionId::Language(lang));
                            }
                        }
                    }
                }
            }
            ActionId::DemoToggleOverride => {
                if self.state.demo_mode {
                    self.state.demo_override = !self.state.demo_override;
                    self.ipc
                        .send(IpcCommand::DemoSetOverride(self.state.demo_override));
                    self.invalidate();
                }
            }
            ActionId::DemoToggleLocked => {
                if self.state.demo_mode {
                    self.state.demo_locked = !self.state.demo_locked;
                    self.ipc
                        .send(IpcCommand::DemoSetLocked(self.state.demo_locked));
                    self.invalidate();
                }
            }
            ActionId::BuyMeACoffee => win_util::open_url(i18n::URL_BUY_ME_A_COFFEE),
            ActionId::GitHubFeedback => win_util::open_url(i18n::URL_GITHUB_ISSUES),
            ActionId::DismissToast => {
                self.state.toast = None;
                self.invalidate();
            }
            ActionId::DismissOfflineBanner => {
                self.state.offline_banner_dismissed = true;
                self.invalidate();
            }
            ActionId::StartService => {
                if !self.state.busy {
                    self.state.connection = ConnectionState::Connecting;
                    self.ensure_service_running();
                    self.invalidate();
                }
            }
            ActionId::RetryConnect => {
                if !self.state.busy {
                    self.state.connection = ConnectionState::Connecting;
                    self.ipc.send(IpcCommand::PollStatus);
                    self.invalidate();
                }
            }
            ActionId::ReportDevice => {
                if self.state.busy {
                    self.state.set_toast_key(ToastKind::Info, ToastKey::Busy);
                    self.invalidate();
                    return;
                }
                if !self.state.service_available() {
                    self.state
                        .set_toast_key(ToastKind::Warning, ToastKey::ProbeOffline);
                    self.invalidate();
                    return;
                }
                self.state.busy = true;
                self.ipc.send(IpcCommand::RunProbe);
                self.invalidate();
            }
            ActionId::SetThermalMode(mode) => {
                if !self.state.feature_writable(Feature::Thermal) {
                    return;
                }
                self.state.busy = true;
                let request = match mode {
                    ThermalMode::Auto => Request::RestoreAuto,
                    other => Request::SetThermalMode { mode: other },
                };
                self.ipc.send(IpcCommand::RunAction {
                    tag: ActionTag::SetMode,
                    request,
                });
                self.invalidate();
            }
            ActionId::SelectFanMode(tab) => {
                self.state.fan_mode_tab = tab;
                match tab {
                    FanModeTab::Auto => self.send_fans(FanSetting::Auto),
                    FanModeTab::Max => self.send_fans(FanSetting::Max),
                    FanModeTab::Manual | FanModeTab::Curve => self.invalidate(),
                }
            }
            ActionId::ToggleFansLinked => {
                self.state.fans_linked = !self.state.fans_linked;
                if self.state.fans_linked {
                    let left_rpm = self.state.manual_rpm_for_visual(0);
                    self.state.set_manual_rpm_for_visual(0, left_rpm);
                    let left_curve = self.state.curve_for_visual(0).to_vec();
                    self.state.curves = [left_curve.clone(), left_curve];
                }
                self.invalidate();
            }
            ActionId::ToggleSwapFans => {
                self.state.settings.swap_fans = !self.state.settings.swap_fans;
                self.persist_settings();
                self.sync_titles_and_tray();
                self.invalidate();
            }
            ActionId::StepManualRpm { visual, delta } => {
                let cur = self.state.manual_rpm_for_visual(visual) as i32;
                let next = (cur + delta).clamp(MIN_MANUAL_RPM as i32, MAX_MANUAL_RPM as i32) as u32;
                self.state.set_manual_rpm_for_visual(visual, next);
                self.invalidate();
            }
            ActionId::FocusInput(target) => {
                self.commit_active_input(false);
                self.state.active_input = Some(target);
                self.state.input_buf = match target {
                    TextInputTarget::FanRpm(v) => self.state.manual_rpm_for_visual(v).to_string(),
                    TextInputTarget::ProfileName => self.state.profile_name_draft.clone(),
                    TextInputTarget::OmenKeyTarget => self.state.settings.omen_key_target.clone(),
                };
                self.invalidate();
            }
            ActionId::ApplyManualFans => self.send_manual_fans(),
            ActionId::CurveAddPoint(visual) => {
                self.state.add_curve_point(visual);
                self.invalidate();
            }
            ActionId::CurveRemovePoint(visual) => {
                self.state.remove_curve_point(visual);
                self.invalidate();
            }
            ActionId::CurveReset(visual) => {
                self.state.reset_curve(visual);
                self.invalidate();
            }
            ActionId::ApplyCurveFans => {
                let setting = FanSetting::Curve {
                    points: self.state.curves.clone(),
                };
                self.send_fans(setting);
            }
            ActionId::ApplyProfile(name) => self.apply_profile_by_name(&name),
            ActionId::DeleteProfile(name) => {
                if self.state.delete_custom_profile(&name) {
                    self.persist_settings();
                    self.state
                        .set_toast_key(ToastKind::Info, ToastKey::ProfileDeleted);
                    self.invalidate();
                }
            }
            ActionId::ExportProfile(name) => {
                if let Some(profile) = self.state.find_profile(&name) {
                    if let Some(path) = crate::lab::save_json_file(self.hwnd, &profile.name) {
                        let board = self
                            .state
                            .status
                            .as_ref()
                            .map(|st| st.board_id.as_str())
                            .unwrap_or("");
                        match crate::lab::export_profile_to_path(board, &profile, &path) {
                            Ok(()) => self.state.set_toast_raw(
                                ToastKind::Success,
                                format!("{} -> {}", profile.name, path.display()),
                            ),
                            Err(e) => self.state.set_toast_raw(ToastKind::Error, e),
                        }
                        self.invalidate();
                    }
                }
            }
            ActionId::ImportProfile => {
                if let Some(path) = crate::lab::pick_file(self.hwnd, false) {
                    match crate::lab::import_profile_from_path(&mut self.state, &path) {
                        Ok(name) => {
                            self.persist_settings();
                            self.state.set_toast_raw(
                                ToastKind::Success,
                                format!("{name} ({})", path.display()),
                            );
                        }
                        Err(e) => self.state.set_toast_raw(ToastKind::Error, e),
                    }
                    self.invalidate();
                }
            }
            ActionId::SaveProfile => {
                if self.state.active_input == Some(TextInputTarget::ProfileName) {
                    self.state.profile_name_draft = std::mem::take(&mut self.state.input_buf);
                    self.state.active_input = None;
                }
                let draft = self.state.profile_name_draft.clone();
                match self.state.save_current_as_profile(&draft) {
                    Ok(_) => {
                        self.persist_settings();
                        self.state
                            .set_toast_key(ToastKind::Success, ToastKey::ProfileSaved);
                    }
                    Err(key) => self.state.set_toast_key(ToastKind::Warning, key),
                }
                self.invalidate();
            }
            ActionId::ToggleAutoSwitchPower => {
                self.state.settings.auto_switch_power = !self.state.settings.auto_switch_power;
                self.persist_settings();
                self.invalidate();
            }
            ActionId::CycleAcProfile => {
                let names: Vec<String> = self
                    .state
                    .all_profiles()
                    .into_iter()
                    .map(|p| p.name)
                    .collect();
                if !names.is_empty() {
                    let cur = names
                        .iter()
                        .position(|n| n.eq_ignore_ascii_case(&self.state.settings.ac_profile_name))
                        .unwrap_or(0);
                    self.state.settings.ac_profile_name = names[(cur + 1) % names.len()].clone();
                    self.persist_settings();
                    self.invalidate();
                }
            }
            ActionId::CycleBatteryProfile => {
                let names: Vec<String> = self
                    .state
                    .all_profiles()
                    .into_iter()
                    .map(|p| p.name)
                    .collect();
                if !names.is_empty() {
                    let cur = names
                        .iter()
                        .position(|n| {
                            n.eq_ignore_ascii_case(&self.state.settings.battery_profile_name)
                        })
                        .unwrap_or(0);
                    self.state.settings.battery_profile_name =
                        names[(cur + 1) % names.len()].clone();
                    self.persist_settings();
                    self.invalidate();
                }
            }
            ActionId::SetKeyboardType(kb_type) => {
                self.state.settings.keyboard_type = kb_type;
                if kb_type != crate::settings::KeyboardType::FourZoneRgb {
                    self.state.kb_selected_zone = None;
                }
                self.persist_settings();
                self.invalidate();
            }
            ActionId::KeyboardTogglePower(on) => {
                self.state.kb_draft.on = on;
                self.invalidate();
            }
            ActionId::KeyboardSelectZone(zone) => {
                self.state.kb_selected_zone = zone;
                self.invalidate();
            }
            ActionId::KeyboardColorPreset(idx) => {
                if let Some((rgb, _)) = KB_COLOR_PRESETS.get(idx) {
                    self.state.kb_draft.on = true;
                    self.state.kb_set_color(*rgb);
                    self.invalidate();
                }
            }
            ActionId::KeyboardThemePreset(idx) => {
                if let Some((_, zones)) = KB_THEME_PRESETS.get(idx) {
                    self.state.kb_draft.on = true;
                    self.state.kb_draft.zones = *zones;
                    self.invalidate();
                }
            }
            ActionId::ApplyKeyboard => {
                if !self.state.feature_writable(Feature::Keyboard) {
                    return;
                }
                let mut kb = self.state.kb_draft;
                match self.state.settings.keyboard_type {
                    crate::settings::KeyboardType::SingleWhite => {
                        if kb.on {
                            kb.zones = [[255, 255, 255]; 4];
                        }
                    }
                    crate::settings::KeyboardType::SingleZoneRgb => {
                        kb.zones = [kb.zones[0]; 4];
                    }
                    crate::settings::KeyboardType::FourZoneRgb => {}
                }
                self.state.busy = true;
                self.ipc.send(IpcCommand::RunAction {
                    tag: ActionTag::SetKeyboard,
                    request: Request::SetKeyboard { keyboard: kb },
                });
                self.invalidate();
            }
            ActionId::SetGpuPower(level) => {
                if !self.state.feature_writable(Feature::GpuPower) {
                    return;
                }
                self.state.busy = true;
                self.ipc.send(IpcCommand::RunAction {
                    tag: ActionTag::SetGpuPower,
                    request: Request::SetGpuPower { level },
                });
                self.invalidate();
            }
            ActionId::RequestMuxMode(mode) => {
                if !self.state.feature_writable(Feature::Mux) {
                    return;
                }
                self.state.modal = ModalState::ConfirmMuxSwitch(mode);
                self.invalidate();
            }
            ActionId::DisableRecommended => {
                if !self.state.service_available() || self.state.busy {
                    return;
                }
                if self.state.recommended_targets().is_empty() {
                    self.state
                        .set_toast_key(ToastKind::Info, ToastKey::NothingToDisable);
                } else {
                    self.state.modal = ModalState::ConfirmDisableRecommended;
                }
                self.invalidate();
            }
            ActionId::ModalCancel => {
                self.state.modal = ModalState::None;
                self.invalidate();
            }
            ActionId::ModalConfirm => {
                let modal = std::mem::take(&mut self.state.modal);
                match modal {
                    ModalState::ConfirmDisableRecommended => {
                        let targets = self.state.recommended_targets();
                        if !targets.is_empty() {
                            self.state.busy = true;
                            self.ipc
                                .send(IpcCommand::DisableRecommended { names: targets });
                        }
                    }
                    ModalState::ConfirmMuxSwitch(mode) => {
                        if self.state.feature_writable(Feature::Mux) {
                            self.state.busy = true;
                            self.ipc.send(IpcCommand::RunAction {
                                tag: ActionTag::SetMuxMode,
                                request: Request::SetMuxMode { mode },
                            });
                        }
                    }
                    ModalState::None => {}
                }
                self.invalidate();
            }
            ActionId::RollbackAll => {
                if !self.state.can_rollback_all() {
                    return;
                }
                self.state.busy = true;
                self.ipc.send(IpcCommand::RunAction {
                    tag: ActionTag::RollbackAll,
                    request: Request::RollbackAllServices,
                });
                self.invalidate();
            }
            ActionId::ToggleService { name, disable } => {
                if !self.state.service_available() || self.state.busy {
                    return;
                }
                self.state.busy = true;
                let tag = if disable {
                    ActionTag::DisableService
                } else {
                    ActionTag::RestoreService
                };
                self.ipc.send(IpcCommand::RunAction {
                    tag,
                    request: Request::SetHpServiceState {
                        name,
                        disabled: disable,
                    },
                });
                self.invalidate();
            }
            ActionId::SetTrayMode(mode) => {
                self.state.settings.tray_mode = mode;
                self.persist_settings();
                self.sync_titles_and_tray();
                self.update_poll_timer();
                self.invalidate();
            }
            ActionId::SetTraySlotFan { slot, visual_fan } => {
                let vf = visual_fan.min(1);
                if slot == 0 {
                    self.state.settings.tray_slot1_fan = vf;
                } else {
                    self.state.settings.tray_slot2_fan = vf;
                }
                self.persist_settings();
                self.sync_titles_and_tray();
                self.invalidate();
            }
            ActionId::SetTrayTempDisplay(mode) => {
                self.state.settings.tray_temp_display = mode;
                self.persist_settings();
                self.sync_titles_and_tray();
                self.update_poll_timer();
                self.invalidate();
            }
            ActionId::SetOmenKeyAction(act) => {
                self.state.settings.omen_key_action = act;
                self.persist_settings();
                self.invalidate();
            }
            ActionId::BrowseOmenTarget => {
                if let Some(path) = crate::lab::pick_any_file(self.hwnd) {
                    let s = path.to_string_lossy().to_string();
                    self.state.settings.omen_key_target = s.clone();
                    if self.state.active_input == Some(TextInputTarget::OmenKeyTarget) {
                        self.state.input_buf = s;
                    }
                    self.persist_settings();
                    self.invalidate();
                }
            }
            ActionId::ToggleStartWithWindows => {
                let next = !self.state.start_with_windows;
                if self.state.demo_mode {
                    self.state.start_with_windows = next;
                    self.state
                        .set_toast_key(ToastKind::Info, ToastKey::StartupDemoNote);
                } else {
                    match win_util::set_start_with_windows(
                        next,
                        self.state.settings.start_minimized,
                    ) {
                        Ok(()) => {
                            self.state.start_with_windows = next;
                            self.state.settings.autostart_opt_out = !next;
                            self.persist_settings();
                            self.state
                                .set_toast_key(ToastKind::Success, ToastKey::StartupUpdated);
                        }
                        Err(e) => self.state.set_toast_raw(ToastKind::Error, e),
                    }
                }
                self.invalidate();
            }
            ActionId::ToggleStartMinimized => {
                self.state.settings.start_minimized = !self.state.settings.start_minimized;
                self.persist_settings();
                if !self.state.demo_mode && self.state.start_with_windows {
                    let _ =
                        win_util::set_start_with_windows(true, self.state.settings.start_minimized);
                }
                self.invalidate();
            }
            ActionId::ToggleCheckUpdatesOnStart => {
                self.state.settings.check_updates_on_start =
                    !self.state.settings.check_updates_on_start;
                self.persist_settings();
                self.invalidate();
            }
            ActionId::CheckUpdatesNow => {
                self.start_update_check();
            }
            ActionId::OpenReleaseUrl => {
                let url = match &self.state.update_state {
                    crate::update::UpdateState::Available { url, .. } => url.as_str(),
                    _ => crate::update::RELEASES_PAGE_URL,
                };
                win_util::open_url(url);
            }
        }
    }

    fn ensure_service_running(&self) {
        self.ipc.send(IpcCommand::EnsureServiceRunning);
    }

    fn restore_autostart(&mut self, saved: Option<bool>) {
        let registered = win_util::is_autostart_enabled();
        self.state.start_with_windows = registered;
        if self.state.settings.should_restore_autostart(saved, registered) {
            match win_util::set_start_with_windows(true, self.state.settings.start_minimized) {
                Ok(()) => self.state.start_with_windows = true,
                Err(e) => self.state.set_toast_raw(ToastKind::Warning, e),
            }
        }
    }

    fn handle_ipc_events(&mut self) {
        let events = self.ipc.drain_events();
        if events.is_empty() {
            return;
        }

        for ev in events {
            match ev {
                IpcEvent::StartupFinished(result) => match result {
                    Ok(saved) => self.restore_autostart(saved),
                    Err(e) => self.state.set_toast_raw(ToastKind::Warning, e),
                },
                IpcEvent::StatusUpdated(status) => {
                    self.state.update_status(status);
                }
                IpcEvent::ServiceNotRunning(msg) => {
                    self.state.connection = ConnectionState::ServiceNotRunning(msg);
                    self.state.status = None;
                }
                IpcEvent::SecurityRejected(msg) => {
                    self.state.connection = ConnectionState::SecurityRejected(msg);
                    self.state.status = None;
                }
                IpcEvent::TransportError(msg) => {
                    self.state.connection = ConnectionState::Error(msg);
                }
                IpcEvent::ActionFinished {
                    tag,
                    result,
                    refreshed_status,
                } => {
                    self.state.busy = false;
                    if let Some(st) = refreshed_status {
                        self.state.update_status(st);
                    } else {
                        self.state.connection = ConnectionState::Connecting;
                    }
                    if matches!(tag, ActionTag::ApplyProfile) {
                        let pending = self.pending_profile.take();
                        self.state.active_profile = if result.is_ok() { pending } else { None };
                    } else if result.is_ok()
                        && matches!(
                            tag,
                            ActionTag::SetMode | ActionTag::SetFans | ActionTag::SetGpuPower
                        )
                    {
                        self.state.active_profile = None;
                    }
                    match result {
                        Ok(()) => {
                            let key = match tag {
                                ActionTag::SetMode => ToastKey::ModeUpdated,
                                ActionTag::SetFans => ToastKey::FansUpdated,
                                ActionTag::ApplyProfile => ToastKey::ProfileApplied,
                                ActionTag::SetKeyboard => ToastKey::KeyboardUpdated,
                                ActionTag::SetGpuPower => ToastKey::GpuUpdated,
                                ActionTag::SetMuxMode => ToastKey::MuxUpdated,
                                ActionTag::DisableService => ToastKey::ServiceDisabled,
                                ActionTag::RestoreService => ToastKey::ServiceRestored,
                                ActionTag::DisableRecommended => ToastKey::RecommendedDone,
                                ActionTag::RollbackAll => ToastKey::RollbackDone,
                            };
                            self.state.set_toast_key(ToastKind::Success, key);
                        }
                        Err((_code, message)) => {
                            self.state.set_toast_raw(ToastKind::Error, message);
                        }
                    }
                }
                IpcEvent::ProbeFinished(res) => {
                    self.state.busy = false;
                    match res {
                        Ok(value) => {
                            let pretty = serde_json::to_string_pretty(&value)
                                .unwrap_or_else(|_| value.to_string());
                            let copied = win_util::copy_text_to_clipboard(self.hwnd, &pretty);
                            let (board, bios) = match &self.state.status {
                                Some(st) => {
                                    (Some(st.board_id.as_str()), Some(st.bios_version.as_str()))
                                }
                                None => (None, None),
                            };
                            let url = build_report_issue_url(board, bios, self.state.lang());
                            win_util::open_url(&url);
                            if copied {
                                self.state
                                    .set_toast_key(ToastKind::Success, ToastKey::ProbeCopied);
                            } else {
                                self.state.set_toast_key(
                                    ToastKind::Warning,
                                    ToastKey::ProbeClipboardFailed,
                                );
                            }
                        }
                        Err(msg) => {
                            self.state.set_toast_raw(ToastKind::Error, msg);
                        }
                    }
                }
            }
        }
        self.sync_titles_and_tray();
        self.invalidate();
    }

    fn scroll_by(&mut self, delta_dip: f32) {
        if self.state.modal != ModalState::None {
            return;
        }
        let layout = self.current_layout();
        let next = (self.state.scroll_y + delta_dip).clamp(0.0, layout.max_scroll);
        if (next - self.state.scroll_y).abs() > 0.1 {
            self.state.scroll_y = next;
            self.invalidate();
        }
    }

    fn quit_all(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_POLL_ID);
            let _ = KillTimer(self.hwnd, 77);
        }
        if self.state.hall.active.is_some() {
            self.state.hall.stop();
        }
        // Drain queued commands before ShutdownAll. In particular a queued
        // status poll must never silently restart the service during handback.
        self.tools.restore_power();
        if let Some(keyboard) = self.automation.original.take() {
            self.ipc.send(IpcCommand::RunAction {
                tag: ActionTag::SetKeyboard,
                request: Request::SetKeyboard { keyboard },
            });
            self.automation.sent = None;
            self.automation.sent_at = None;
        }
        self.ipc.shutdown();
        // A quick quit may have overtaken the startup completion window message.
        for event in self.ipc.drain_events() {
            if let IpcEvent::StartupFinished(Ok(saved)) = event {
                self.restore_autostart(saved);
            }
        }
        self.tools.restore_camera();
        if !self.state.demo_mode && !crate::ipc::shutdown_all(self.hwnd, self.state.lang()) {
            self.ipc = IpcClient::start(self.hwnd.0 as isize, false);
            self.state.connection = ConnectionState::Connecting;
            self.state.busy = false;
            self.pending_profile = None;
            self.shutting_down = false;
            self.update_poll_timer();
            self.ipc.send(IpcCommand::PollStatus);
            self.invalidate();
            return;
        }
        if let Some(mut tray) = self.tray.take() {
            tray.remove_all();
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn shutdown(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_POLL_ID);
        }
        if let Some(tray) = &mut self.tray {
            tray.remove_all();
        }
        if let Some(omen) = &mut self.omen_listener {
            omen.shutdown();
        }
        if let Some(keyboard) = self.automation.original.take() {
            self.ipc.send(IpcCommand::RunAction {
                tag: ActionTag::SetKeyboard,
                request: Request::SetKeyboard { keyboard },
            });
        }
        self.ipc.shutdown();
        self.renderer.drop_render_target();
        unsafe {
            if let Some(ic) = self.icon_big.take() {
                let _ = DestroyIcon(ic);
            }
            if let Some(ic) = self.icon_small.take() {
                let _ = DestroyIcon(ic);
            }
        }
    }
}

pub fn run(config: LaunchConfig) -> i32 {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let result = run_inner(config);

    unsafe {
        CoUninitialize();
    }
    result
}

fn run_inner(config: LaunchConfig) -> i32 {
    let hinstance = match unsafe { GetModuleHandleW(PCWSTR::null()) } {
        Ok(h) => h,
        Err(_) => return 1,
    };

    let class_name = if config.demo_mode {
        WINDOW_CLASS_NAME_DEMO
    } else {
        WINDOW_CLASS_NAME
    };
    let class_wide = to_wide_null(class_name);

    let icon_big = icon::create_app_icon(32);
    let icon_small = icon::create_app_icon(16);

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hIcon: icon_big.unwrap_or_default(),
        hIconSm: icon_small.unwrap_or_default(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        hbrBackground: HBRUSH::default(),
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };

    if unsafe { RegisterClassExW(&wc) } == 0 {
        return 1;
    }

    let renderer = match Renderer::new() {
        Ok(r) => r,
        Err(_) => return 1,
    };

    let mut settings = if config.demo_mode {
        UiSettings::default()
    } else {
        UiSettings::load()
    };
    if let Some(lang) = config.initial_lang {
        settings.lang = lang;
    }
    if let Some(tm) = config.initial_tray_mode {
        settings.tray_mode = tm;
    }
    if let Some(tt) = config.initial_tray_temp {
        settings.tray_temp_display = tt;
    }

    let start_with_windows = if config.demo_mode {
        false
    } else {
        win_util::is_autostart_enabled()
    };

    let mut state = AppState::new(config.demo_mode, settings, start_with_windows);
    if let Some(page) = config.initial_page {
        state.page = page;
    }
    if let Some(tab) = config.initial_fan_tab {
        state.fan_mode_tab = tab;
        state.fans_synced = true;
    }
    state.demo_override = config.demo_override;
    state.demo_locked = config.demo_locked;

    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let work_w = (work.right - work.left).max(860);
    let work_h = (work.bottom - work.top).max(600);

    let init_w = (DEFAULT_LOGICAL_W as i32).min(work_w - 40);
    let init_h = (DEFAULT_LOGICAL_H as i32).min(work_h - 40);
    let init_x = work.left + (work_w - init_w) / 2;
    let init_y = work.top + (work_h - init_h) / 2;

    let title_str = if config.demo_mode {
        i18n::strings(state.lang()).window_title_demo
    } else {
        i18n::strings(state.lang()).window_title
    };
    let title_wide = to_wide_null(title_str);

    let mut boxed = Box::new(AppWindow {
        taskbar_created: unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) },
        shutting_down: false,
        hwnd: HWND::default(),
        dpi: 96.0,
        client_px_w: init_w as u32,
        client_px_h: init_h as u32,
        visible: !config.start_minimized,
        tracking_mouse: false,
        hovered: None,
        hover_interactive: false,
        drag: DragState::None,
        recorder: Default::default(),
        tools: Default::default(),
        automation: Default::default(),
        pending_profile: None,
        last_ac_state: None,
        state,
        renderer,
        ipc: IpcClient::start(0, config.demo_mode),
        omen_listener: None,
        tray: None,
        icon_big,
        icon_small,
        update_rx: None,
    });

    let ptr = &mut *boxed as *mut AppWindow as *const c_void;

    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            init_x,
            init_y,
            init_w,
            init_h,
            HWND::default(),
            None,
            hinstance,
            Some(ptr),
        )
    } {
        Ok(h) => h,
        Err(_) => return 1,
    };

    let app_ptr = Box::into_raw(boxed);
    unsafe {
        let app = &mut *app_ptr;
        app.hwnd = hwnd;
        app.state.hall.register(hwnd);

        apply_dark_titlebar(hwnd);

        if let Some(ic) = app.icon_big {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(ic.0 as isize),
            );
        }
        if let Some(ic) = app.icon_small {
            SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(ic.0 as isize),
            );
        }

        let dpi = GetDpiForWindow(hwnd).max(96);
        app.dpi = dpi as f32;
        let scale = app.dpi / 96.0;
        let desired_client_w = (DEFAULT_LOGICAL_W * scale).round() as i32;
        let desired_client_h = (DEFAULT_LOGICAL_H * scale).round() as i32;
        let mut adj = RECT {
            left: 0,
            top: 0,
            right: desired_client_w,
            bottom: desired_client_h,
        };
        let _ =
            AdjustWindowRectExForDpi(&mut adj, WS_OVERLAPPEDWINDOW, false, WS_EX_APPWINDOW, dpi);
        let final_w = (adj.right - adj.left).min(work_w - 24);
        let final_h = (adj.bottom - adj.top).min(work_h - 24);
        let final_x = work.left + (work_w - final_w) / 2;
        let final_y = work.top + (work_h - final_h) / 2;
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            final_x,
            final_y,
            final_w,
            final_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        let mut cr = RECT::default();
        if GetClientRect(hwnd, &mut cr).is_ok() {
            app.client_px_w = (cr.right - cr.left).max(1) as u32;
            app.client_px_h = (cr.bottom - cr.top).max(1) as u32;
        }

        app.ipc.shutdown();
        app.ipc = IpcClient::start(hwnd.0 as isize, app.state.demo_mode);
        if !app.state.demo_mode && app.state.settings.check_updates_on_start {
            app.start_update_check();
        }
        if !app.state.demo_mode {
            app.omen_listener = OmenKeyListener::start(hwnd.0 as isize);
        }

        app.refresh_power_source(false);

        let logo_icon = app.icon_small.or(app.icon_big).unwrap_or_default();
        app.tray = Some(TrayManager::new(hwnd, logo_icon));
        app.refresh_jump_list();
        app.sync_titles_and_tray();

        if app.state.demo_mode {
            if app.state.demo_override {
                app.ipc.send(IpcCommand::DemoSetOverride(true));
            }
            if app.state.demo_locked {
                app.ipc.send(IpcCommand::DemoSetLocked(true));
            }
        }
        app.ensure_service_running();

        if config.start_minimized {
            app.hide_to_tray();
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
            app.update_poll_timer();
            app.invalidate();
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, HWND::default(), 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let mut app = Box::from_raw(app_ptr);
        app.shutdown();
    }

    msg.wParam.0 as i32
}

fn apply_dark_titlebar(hwnd: HWND) {
    unsafe {
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let caption = theme::DWM_CAPTION_COLORREF;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let text = theme::DWM_TEXT_COLORREF;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TEXT_COLOR,
            &text as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
        let border = theme::DWM_BORDER_COLORREF;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppWindow;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    if msg != 0 && msg == app.taskbar_created {
        let title = app.window_title();
        if let Some(tray) = &mut app.tray {
            tray.taskbar_created(&app.state, title);
        }
        return LRESULT(0);
    }
    // Shell elevation and native warnings can pump nested messages.
    if app.shutting_down && !matches!(msg, WM_DESTROY | WM_CLOSE | WM_PAINT) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_CREATE => LRESULT(0),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            app.handle_paint();
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if w > 0 && h > 0 {
                app.client_px_w = w;
                app.client_px_h = h;
                app.renderer.resize(w, h, app.dpi);
                app.invalidate();
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            let scale = (app.dpi / 96.0).max(1.0);
            mmi.ptMinTrackSize.x = (MIN_LOGICAL_W * scale).round() as i32;
            mmi.ptMinTrackSize.y = (MIN_LOGICAL_H * scale).round() as i32;
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as f32;
            if new_dpi >= 96.0 {
                app.dpi = new_dpi;
            }
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            app.renderer
                .resize(app.client_px_w, app.client_px_h, app.dpi);
            app.invalidate();
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !app.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    app.tracking_mouse = true;
                }
            }
            let (px, py) = lparam_to_dip(lparam, app.dpi);
            app.handle_mouse_move(px, py);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.tracking_mouse = false;
            if app.drag == DragState::None && (app.hovered.is_some() || app.hover_interactive) {
                app.hovered = None;
                app.hover_interactive = false;
                app.invalidate();
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let ht = (lparam.0 & 0xFFFF) as u32;
            if ht == 1 {
                let cursor_id = if app.hover_interactive || app.drag != DragState::None {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    SetCursor(cur);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let (px, py) = lparam_to_dip(lparam, app.dpi);
            app.handle_mouse_down(px, py);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (px, py) = lparam_to_dip(lparam, app.dpi);
            app.handle_mouse_up(px, py);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            let step = -(delta as f32 / 120.0) * 48.0;
            app.scroll_by(step);
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                app.handle_char(ch);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if app.state.active_input.is_some() {
                if vk == VK_RETURN.0 {
                    app.commit_active_input(true);
                    app.invalidate();
                    return LRESULT(0);
                }
                if vk == VK_ESCAPE.0 {
                    app.state.active_input = None;
                    app.state.input_buf.clear();
                    app.invalidate();
                    return LRESULT(0);
                }
                if vk == VK_BACK.0 {
                    app.state.input_buf.pop();
                    app.invalidate();
                    return LRESULT(0);
                }
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 && app.state.modal != ModalState::None {
                app.state.modal = ModalState::None;
                app.invalidate();
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 {
                app.scroll_by(40.0);
                return LRESULT(0);
            }
            if vk == VK_UP.0 {
                app.scroll_by(-40.0);
                return LRESULT(0);
            }
            if vk == VK_NEXT.0 {
                app.scroll_by(220.0);
                return LRESULT(0);
            }
            if vk == VK_PRIOR.0 {
                app.scroll_by(-220.0);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_HOTKEY if wparam.0 == 781 => {
            app.recorder.event("user_blackout");
            app.state.hall.mark();
            app.invalidate();
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 == windows::Win32::UI::WindowsAndMessaging::PBT_POWERSETTINGCHANGE as usize
                && lparam.0 != 0
            {
                let old = app.state.hall.open;
                app.state.hall.notify(lparam.0 as *const _);
                if old != app.state.hall.open {
                    app.recorder.event(if app.state.hall.open == Some(true) {
                        "lid_open"
                    } else {
                        "lid_closed"
                    });
                }
                let setting =
                    lparam.0 as *const windows::Win32::System::Power::POWERBROADCAST_SETTING;
                if (*setting).PowerSetting
                    == windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE
                    && (*setting).DataLength == 4
                {
                    app.recorder.event(if (*setting).Data[0] == 0 {
                        "display_off"
                    } else {
                        "display_on"
                    });
                }

                if app.state.page == Page::Hall {
                    app.invalidate();
                }
            }
            if wparam.0 == 4 {
                app.recorder.event("suspend");
                app.state.hall.suspend();
            } else if wparam.0 == 18 {
                app.recorder.event("resume");
                app.state.hall.resume();
            }
            if wparam.0 == PBT_APMPOWERSTATUSCHANGE {
                app.refresh_power_source(true);
                app.invalidate();
            }
            LRESULT(1)
        }
        WM_TIMER => {
            if wparam.0 == 52 {
                if !app.state.demo_mode {
                    app.state.hall.temps = app
                        .state
                        .status
                        .as_ref()
                        .map_or([None, None], |s| [s.cpu_temp_c, s.gpu_temp_c]);
                }
                app.state.hall.tick();
                if app.state.hall.active.is_none() {
                    let _ = KillTimer(hwnd, 52);
                }
                if app.state.page == Page::Hall {
                    app.invalidate();
                }
            }
            if wparam.0 == 77 {
                let _ = KillTimer(hwnd, 77);
                let n = app.automation.waiting;
                if n > 0 {
                    app.omen_action(n);
                }
            }
            if wparam.0 == TIMER_POLL_ID {
                app.poll_update_check();
            }
            if wparam.0 == TIMER_POLL_ID && !app.state.demo_mode {
                app.lab_tick();
            }
            if wparam.0 == TIMER_POLL_ID && !app.state.busy {
                app.refresh_power_source(true);
                app.ipc.send(IpcCommand::PollStatus);
            }
            LRESULT(0)
        }
        WM_APP_IPC_EVENT => {
            app.handle_ipc_events();
            LRESULT(0)
        }
        WM_APP_OMEN_TOGGLE => {
            if app.state.settings.lab.double == 0 && app.state.settings.lab.hold == 0 {
                app.omen_action(1);
            } else {
                let a = &mut app.automation;
                if a.waiting == 0 {
                    a.pressed = Some(std::time::Instant::now())
                }
                a.waiting = a.waiting.saturating_add(1);
                if a.waiting >= 2 && app.state.settings.lab.hold == 0 {
                    let _ = KillTimer(hwnd, 77);
                    app.omen_action(2);
                } else {
                    let _ = SetTimer(hwnd, 77, 650, None);
                }
            }
            LRESULT(0)
        }
        WM_APP_SHUTDOWN_ALL => {
            app.quit_all();
            LRESULT(0)
        }
        WM_APP_WAKE_INSTANCE => {
            app.show_from_tray();
            LRESULT(0)
        }
        WM_APP_TRAY_SLOT1 => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    if app.state.settings.tray_mode == TrayMode::TwoFans {
                        let vf = app.state.settings.tray_slot1_fan;
                        app.open_fans_for_visual(vf);
                    } else {
                        app.toggle_visibility();
                    }
                }
                WM_RBUTTONUP => {
                    if let Some(tray) = &app.tray {
                        tray.show_context_menu(&app.state);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_TRAY_SLOT2 => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    if app.state.settings.tray_mode == TrayMode::TwoFans {
                        let vf = app.state.settings.tray_slot2_fan;
                        app.open_fans_for_visual(vf);
                    } else {
                        app.toggle_visibility();
                    }
                }
                WM_RBUTTONUP => {
                    if let Some(tray) = &app.tray {
                        tray.show_context_menu(&app.state);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_TRAY_TEMP => {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    app.state.page = Page::Status;
                    app.state.scroll_y = 0.0;
                    app.show_from_tray();
                }
                WM_RBUTTONUP => {
                    if let Some(tray) = &app.tray {
                        tray.show_context_menu(&app.state);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = (wparam.0 & 0xFFFF) as u16;
            match cmd {
                TRAY_CMD_OPEN => app.show_from_tray(),
                TRAY_CMD_QUIT => app.quit_all(),
                TRAY_CMD_FAN_AUTO => {
                    app.state.fan_mode_tab = FanModeTab::Auto;
                    app.send_fans(FanSetting::Auto);
                }
                TRAY_CMD_FAN_MAX => {
                    app.state.fan_mode_tab = FanModeTab::Max;
                    app.send_fans(FanSetting::Max);
                }
                TRAY_CMD_FAN_3000 => {
                    app.state.fan_mode_tab = FanModeTab::Manual;
                    app.state.manual_rpm = [3000, 3000];
                    app.send_fans(FanSetting::Manual { rpm: [3000, 3000] });
                }
                TRAY_CMD_FAN_4000 => {
                    app.state.fan_mode_tab = FanModeTab::Manual;
                    app.state.manual_rpm = [4000, 4000];
                    app.send_fans(FanSetting::Manual { rpm: [4000, 4000] });
                }
                TRAY_CMD_FAN_5000 => {
                    app.state.fan_mode_tab = FanModeTab::Manual;
                    app.state.manual_rpm = [5000, 5000];
                    app.send_fans(FanSetting::Manual { rpm: [5000, 5000] });
                }
                id if (TRAY_CMD_PROFILE_BASE..=TRAY_CMD_PROFILE_MAX).contains(&id) => {
                    let idx = (id - TRAY_CMD_PROFILE_BASE) as usize;
                    let profiles = app.state.all_profiles();
                    if let Some(p) = profiles.get(idx) {
                        let name = p.name.clone();
                        app.apply_profile_by_name(&name);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_QUERYENDSESSION => {
            app.recorder.event("shutdown");
            LRESULT(1)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_ENDSESSION => {
            if wparam.0 != 0 {
                app.recorder.event("endsession");
                app.tools.restore_on_shutdown();
                if let Some(keyboard) = app.automation.original.take() {
                    app.ipc.send(IpcCommand::RunAction {
                        tag: ActionTag::SetKeyboard,
                        request: Request::SetKeyboard { keyboard },
                    });
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            app.hide_to_tray();
            if !app.state.settings.first_close_notice_shown {
                app.state.settings.first_close_notice_shown = true;
                app.persist_settings();
                let notice = i18n::strings(app.state.lang()).first_close_notice;
                if let Some(tray) = &mut app.tray {
                    tray.show_notification("V-Control", notice);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn lparam_to_dip(lparam: LPARAM, dpi: f32) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as u16 as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
    let scale = (dpi / 96.0).max(1.0);
    (x_px / scale, y_px / scale)
}
