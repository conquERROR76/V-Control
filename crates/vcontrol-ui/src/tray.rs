//! Multi-icon system tray manager (`Shell_NotifyIconW`).
//! Supports either one bykyo logo icon or two live fan RPM icons (L & R),
//! plus an optional live temperature tray icon and a rich localized context menu.

use vcontrol_core::control::Feature;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, SM_CXSMICON, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
    WM_NULL,
};

use crate::i18n;
use crate::icon;
use crate::settings::{TrayMode, TrayTempDisplay};
use crate::state::AppState;
use crate::win_util::to_wide_null;

pub const WM_APP_TRAY_SLOT1: u32 = WM_APP + 10;
pub const WM_APP_TRAY_SLOT2: u32 = WM_APP + 11;
pub const WM_APP_TRAY_TEMP: u32 = WM_APP + 12;

pub const TRAY_CMD_OPEN: u16 = 1001;
pub const TRAY_CMD_QUIT: u16 = 1002;
pub const TRAY_CMD_FAN_AUTO: u16 = 1100;
pub const TRAY_CMD_FAN_MAX: u16 = 1101;
pub const TRAY_CMD_FAN_3000: u16 = 1102;
pub const TRAY_CMD_FAN_4000: u16 = 1103;
pub const TRAY_CMD_FAN_5000: u16 = 1104;
pub const TRAY_CMD_PROFILE_BASE: u16 = 1200;
pub const TRAY_CMD_PROFILE_MAX: u16 = 1231;

const UID_SLOT1: u32 = 1;
const UID_SLOT2: u32 = 2;
const UID_TEMP: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
enum SlotKey {
    Logo,
    Fan {
        hundreds: Option<u32>,
        is_right: bool,
        thermal_override: bool,
    },
    Temp {
        temp_c: Option<u32>,
        is_gpu: bool,
    },
}

struct TraySlot {
    uid: u32,
    callback_msg: u32,
    added: bool,
    owned_icon: Option<HICON>,
    last_key: Option<SlotKey>,
    last_tip: String,
}

impl TraySlot {
    fn new(uid: u32, callback_msg: u32) -> Self {
        Self {
            uid,
            callback_msg,
            added: false,
            owned_icon: None,
            last_key: None,
            last_tip: String::new(),
        }
    }

    fn sync(&mut self, hwnd: HWND, key: SlotKey, tip: &str, icon_size: i32, shared_logo: HICON) {
        let need_icon = self.last_key.as_ref() != Some(&key) || !self.added;
        let need_tip = self.last_tip != tip || !self.added;
        if !need_icon && !need_tip {
            return;
        }

        let hicon = if need_icon {
            self.destroy_owned_icon();
            match &key {
                SlotKey::Logo => shared_logo,
                SlotKey::Fan {
                    hundreds,
                    is_right,
                    thermal_override,
                } => {
                    let rpm = hundreds.map(|h| h * 100);
                    let created =
                        icon::create_fan_tray_icon(icon_size, rpm, *is_right, *thermal_override);
                    if let Some(ic) = created {
                        self.owned_icon = Some(ic);
                        ic
                    } else {
                        shared_logo
                    }
                }
                SlotKey::Temp { temp_c, is_gpu } => {
                    let created = icon::create_temp_tray_icon(icon_size, *temp_c, *is_gpu);
                    if let Some(ic) = created {
                        self.owned_icon = Some(ic);
                        ic
                    } else {
                        shared_logo
                    }
                }
            }
        } else {
            self.owned_icon.unwrap_or(shared_logo)
        };

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: self.uid,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: self.callback_msg,
            hIcon: hicon,
            ..Default::default()
        };
        let wide: Vec<u16> = tip.encode_utf16().collect();
        let max = nid.szTip.len().saturating_sub(1);
        let len = wide.len().min(max);
        nid.szTip[..len].copy_from_slice(&wide[..len]);
        nid.szTip[len] = 0;

        unsafe {
            self.add_or_modify(&nid);
        }
        self.last_key = Some(key);
        self.last_tip = tip.to_string();
    }

    unsafe fn add_or_modify(&mut self, nid: &NOTIFYICONDATAW) {
        if self.added && !Shell_NotifyIconW(NIM_MODIFY, nid).as_bool() {
            self.added = false;
        }
        if !self.added {
            self.added = Shell_NotifyIconW(NIM_ADD, nid).as_bool();
        }
    }

    fn remove(&mut self, hwnd: HWND) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: self.uid,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
        self.destroy_owned_icon();
        self.last_key = None;
        self.last_tip.clear();
    }

    fn destroy_owned_icon(&mut self) {
        if let Some(ic) = self.owned_icon.take() {
            unsafe {
                let _ = DestroyIcon(ic);
            }
        }
    }
}

pub struct TrayManager {
    hwnd: HWND,
    logo_icon: HICON,
    slot1: TraySlot,
    slot2: TraySlot,
    slot_temp: TraySlot,
}

impl TrayManager {
    pub fn new(hwnd: HWND, logo_icon: HICON) -> Self {
        Self {
            hwnd,
            logo_icon,
            slot1: TraySlot::new(UID_SLOT1, WM_APP_TRAY_SLOT1),
            slot2: TraySlot::new(UID_SLOT2, WM_APP_TRAY_SLOT2),
            slot_temp: TraySlot::new(UID_TEMP, WM_APP_TRAY_TEMP),
        }
    }

    /// Synchronizes tray icons with current `AppState` (mode, live RPM, temps, override).
    pub fn sync(&mut self, state: &AppState, window_title: &str) {
        let icon_size = unsafe { GetSystemMetrics(SM_CXSMICON).clamp(16, 32) };
        let ov = state.thermal_override_active();
        let s = i18n::strings(state.lang());

        match state.settings.tray_mode {
            TrayMode::SingleLogo => {
                self.slot2.remove(self.hwnd);
                let tip = match (state.visual_fan_rpm(0), state.visual_fan_rpm(1)) {
                    (Some(l), Some(r)) => format!("{window_title}\nL: {l} RPM · R: {r} RPM"),
                    _ => window_title.to_string(),
                };
                self.slot1
                    .sync(self.hwnd, SlotKey::Logo, &tip, icon_size, self.logo_icon);
            }
            TrayMode::TwoFans => {
                // Slot 1
                let fan1 = state.settings.tray_slot1_fan.min(1);
                let hw1 = state.visual_to_hw_fan(fan1);
                let role1 = if hw1 == 0 { "CPU" } else { "GPU" };
                let rpm1 = state.visual_fan_rpm(fan1);
                let h1 = rpm1.map(|r| ((r + 50) / 100).min(99));
                let label1 = if fan1 == 0 {
                    s.metric_fan_left
                } else {
                    s.metric_fan_right
                };
                let tip1 = match rpm1 {
                    Some(r) => format!("V-Control — {label1} ({role1}): {r} RPM"),
                    None => format!("V-Control — {label1} ({role1}): —"),
                };
                self.slot1.sync(
                    self.hwnd,
                    SlotKey::Fan {
                        hundreds: h1,
                        is_right: fan1 == 1,
                        thermal_override: ov,
                    },
                    &tip1,
                    icon_size,
                    self.logo_icon,
                );

                // Slot 2
                let fan2 = state.settings.tray_slot2_fan.min(1);
                let hw2 = state.visual_to_hw_fan(fan2);
                let role2 = if hw2 == 0 { "CPU" } else { "GPU" };
                let rpm2 = state.visual_fan_rpm(fan2);
                let h2 = rpm2.map(|r| ((r + 50) / 100).min(99));
                let label2 = if fan2 == 0 {
                    s.metric_fan_left
                } else {
                    s.metric_fan_right
                };
                let tip2 = match rpm2 {
                    Some(r) => format!("V-Control — {label2} ({role2}): {r} RPM"),
                    None => format!("V-Control — {label2} ({role2}): —"),
                };
                self.slot2.sync(
                    self.hwnd,
                    SlotKey::Fan {
                        hundreds: h2,
                        is_right: fan2 == 1,
                        thermal_override: ov,
                    },
                    &tip2,
                    icon_size,
                    self.logo_icon,
                );
            }
            TrayMode::TwoTemps => {
                let cpu = state.status.as_ref().and_then(|st| st.cpu_temp_c);
                let tip1 = match cpu {
                    Some(t) => format!("V-Control — CPU: {t} °C"),
                    None => "V-Control — CPU: —".to_string(),
                };
                self.slot1.sync(
                    self.hwnd,
                    SlotKey::Temp {
                        temp_c: cpu,
                        is_gpu: false,
                    },
                    &tip1,
                    icon_size,
                    self.logo_icon,
                );

                let gpu = state.status.as_ref().and_then(|st| st.gpu_temp_c);
                let tip2 = match gpu {
                    Some(t) => format!("V-Control — GPU: {t} °C"),
                    None => "V-Control — GPU: —".to_string(),
                };
                self.slot2.sync(
                    self.hwnd,
                    SlotKey::Temp {
                        temp_c: gpu,
                        is_gpu: true,
                    },
                    &tip2,
                    icon_size,
                    self.logo_icon,
                );
            }
        }

        // Optional temperature tray icon (suppressed when TwoTemps already shows both)
        if state.settings.tray_mode == TrayMode::TwoTemps {
            self.slot_temp.remove(self.hwnd);
        } else {
            match state.settings.tray_temp_display {
                TrayTempDisplay::Off => {
                    self.slot_temp.remove(self.hwnd);
                }
                TrayTempDisplay::Cpu => {
                    let temp = state.status.as_ref().and_then(|st| st.cpu_temp_c);
                    let tip = match temp {
                        Some(t) => format!("V-Control — CPU: {t} °C"),
                        None => "V-Control — CPU: —".to_string(),
                    };
                    self.slot_temp.sync(
                        self.hwnd,
                        SlotKey::Temp {
                            temp_c: temp,
                            is_gpu: false,
                        },
                        &tip,
                        icon_size,
                        self.logo_icon,
                    );
                }
                TrayTempDisplay::Gpu => {
                    let temp = state.status.as_ref().and_then(|st| st.gpu_temp_c);
                    let tip = match temp {
                        Some(t) => format!("V-Control — GPU: {t} °C"),
                        None => "V-Control — GPU: —".to_string(),
                    };
                    self.slot_temp.sync(
                        self.hwnd,
                        SlotKey::Temp {
                            temp_c: temp,
                            is_gpu: true,
                        },
                        &tip,
                        icon_size,
                        self.logo_icon,
                    );
                }
            }
        }
    }

    pub fn taskbar_created(&mut self, state: &AppState, title: &str) {
        self.slot1.added = false;
        self.slot2.added = false;
        self.slot_temp.added = false;
        self.sync(state, title);
    }

    pub fn show_notification(&mut self, title: &str, body: &str) {
        // Include complete icon data so a lost icon can be re-added with the balloon.
        let slot = &mut self.slot1;
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: slot.uid,
            uFlags: NIF_INFO | NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: slot.callback_msg,
            hIcon: slot.owned_icon.unwrap_or(self.logo_icon),
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        for (dest, src) in nid
            .szTip
            .iter_mut()
            .take(127)
            .zip(slot.last_tip.encode_utf16())
        {
            *dest = src;
        }
        let title_w: Vec<u16> = title.encode_utf16().collect();
        let t_len = title_w.len().min(nid.szInfoTitle.len().saturating_sub(1));
        nid.szInfoTitle[..t_len].copy_from_slice(&title_w[..t_len]);
        nid.szInfoTitle[t_len] = 0;

        let body_w: Vec<u16> = body.encode_utf16().collect();
        let b_len = body_w.len().min(nid.szInfo.len().saturating_sub(1));
        nid.szInfo[..b_len].copy_from_slice(&body_w[..b_len]);
        nid.szInfo[b_len] = 0;

        unsafe {
            slot.add_or_modify(&nid);
        }
    }

    pub fn needs_background_poll(state: &AppState) -> bool {
        matches!(
            state.settings.tray_mode,
            TrayMode::TwoFans | TrayMode::TwoTemps
        ) || state.settings.tray_temp_display != TrayTempDisplay::Off
    }

    pub fn show_context_menu(&self, state: &AppState) {
        let s = i18n::strings(state.lang());
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            // Profiles submenu
            if let Ok(prof_menu) = CreatePopupMenu() {
                let profiles = state.all_profiles();
                for (idx, p) in profiles.iter().take(32).enumerate() {
                    let mut flags = MF_STRING;
                    if !state.can_apply_profile(p) {
                        flags |= MF_GRAYED;
                    }
                    if state
                        .active_profile
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(&p.name))
                    {
                        flags |= MF_CHECKED;
                    }
                    let label_w = to_wide_null(i18n::profile_label(&p.name, state.lang()));
                    let _ = AppendMenuW(
                        prof_menu,
                        flags,
                        (TRAY_CMD_PROFILE_BASE + idx as u16) as usize,
                        PCWSTR(label_w.as_ptr()),
                    );
                }
                let title_w = to_wide_null(s.tray_profiles);
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    prof_menu.0 as usize,
                    PCWSTR(title_w.as_ptr()),
                );
            }

            // Fan Presets submenu
            if let Ok(fan_menu) = CreatePopupMenu() {
                let can_fan = state.feature_writable(Feature::Fan);
                let fflags = if can_fan {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                };
                let items: [(u16, &str); 5] = [
                    (TRAY_CMD_FAN_AUTO, s.fan_mode_auto),
                    (TRAY_CMD_FAN_MAX, s.fan_mode_max),
                    (TRAY_CMD_FAN_3000, "3000 RPM"),
                    (TRAY_CMD_FAN_4000, "4000 RPM"),
                    (TRAY_CMD_FAN_5000, "5000 RPM"),
                ];
                for (id, label) in items {
                    let w = to_wide_null(label);
                    let _ = AppendMenuW(fan_menu, fflags, id as usize, PCWSTR(w.as_ptr()));
                }
                let title_w = to_wide_null(s.tray_fan_presets);
                let _ = AppendMenuW(
                    menu,
                    MF_POPUP,
                    fan_menu.0 as usize,
                    PCWSTR(title_w.as_ptr()),
                );
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let open_w = to_wide_null(s.tray_show);
            let quit_w = to_wide_null(s.tray_quit);
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_OPEN as usize,
                PCWSTR(open_w.as_ptr()),
            );
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                TRAY_CMD_QUIT as usize,
                PCWSTR(quit_w.as_ptr()),
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }

    pub fn remove_all(&mut self) {
        self.slot1.remove(self.hwnd);
        self.slot2.remove(self.hwnd);
        self.slot_temp.remove(self.hwnd);
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        self.remove_all();
    }
}
