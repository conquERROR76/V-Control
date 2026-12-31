//! Minimal, low-overhead system-wide Webcam Mirror Mode.
//!
//! Strategy (hybrid, lowest-overhead first):
//! 1. Hardware / driver horizontal flip (`IAMVideoControl::SetMode(VideoControlFlag_FlipHorizontal)`):
//!    0% CPU, modifies the physical webcam directly across all applications if the driver supports it.
//! 2. On-demand Windows 11 native virtual camera (`MFCreateVirtualCamera` + `vcontrol_vcam.dll`):
//!    0% CPU when idle (physical webcam stays closed until an app opens "V-Control Mirror"),
//!    and <1% CPU in-place scanline flip while streaming. Cleanly removed on disable or exit.

#[cfg(test)]
use crate::i18n::Lang;
use crate::state::AppState;
use crate::win_util::to_wide_null;

use super::l10n;

const VCAM_CLSID_STR: &str = "{7A3E91C4-4D2B-4F8A-9E61-5C8B2D4E7F01}";
const VCAM_FRIENDLY_NAME: &str = "V-Control Mirror";
const VIDEO_CONTROL_FLAG_FLIP_HORIZONTAL: i32 = 0x0001;

#[derive(Default)]
enum MirrorState {
    #[default]
    Off,
    Demo,
    #[cfg(windows)]
    Hardware {
        orig_flags: i32,
    },
    #[cfg(windows)]
    VirtualCamera {
        vcam: windows::Win32::Media::MediaFoundation::IMFVirtualCamera,
    },
}

#[derive(Default)]
pub struct WebcamMirror {
    state: MirrorState,
}

impl WebcamMirror {
    pub fn is_enabled(&self) -> bool {
        !matches!(self.state, MirrorState::Off)
    }

    pub fn toggle(&mut self, app: &AppState) {
        let lang = app.lang();
        if app.demo_mode {
            self.state = match self.state {
                MirrorState::Off => MirrorState::Demo,
                _ => MirrorState::Off,
            };
            return;
        }

        if self.is_enabled() {
            self.restore_silent();
            show_notice(l10n::webcam_title(lang), l10n::webcam_disabled(lang), false);
            return;
        }

        #[cfg(windows)]
        {
            // 1. Try zero-CPU hardware/driver horizontal flip first
            if let Ok(orig_flags) = try_hardware_flip(true, None) {
                self.state = MirrorState::Hardware { orig_flags };
                show_notice(
                    l10n::webcam_title(lang),
                    l10n::webcam_hw_enabled(lang),
                    false,
                );
                return;
            }

            // 2. Fallback to ultra-lightweight on-demand Windows 11 Virtual Camera
            match start_virtual_camera() {
                Ok(vcam) => {
                    self.state = MirrorState::VirtualCamera { vcam };
                    show_notice(
                        l10n::webcam_title(lang),
                        l10n::webcam_vcam_enabled(lang),
                        false,
                    );
                }
                Err(reason) => {
                    show_notice(
                        l10n::webcam_title(lang),
                        &l10n::webcam_failed(lang, &reason),
                        true,
                    );
                }
            }
        }
    }

    pub fn restore_silent(&mut self) {
        let prev = std::mem::take(&mut self.state);
        match prev {
            MirrorState::Off | MirrorState::Demo => {}
            #[cfg(windows)]
            MirrorState::Hardware { orig_flags } => {
                let _ = try_hardware_flip(false, Some(orig_flags));
            }
            #[cfg(windows)]
            MirrorState::VirtualCamera { vcam } => unsafe {
                let _ = vcam.Stop();
                let _ = vcam.Remove();
                drop(vcam);
                let _ = windows::Win32::Media::MediaFoundation::MFShutdown();
            },
        }
    }
}

impl Drop for WebcamMirror {
    fn drop(&mut self) {
        self.restore_silent();
    }
}

#[cfg(windows)]
fn show_notice(title: &str, body: &str, warn: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
    };
    let t = to_wide_null(title);
    let b = to_wide_null(body);
    let flags = MB_OK | if warn { MB_ICONWARNING } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(HWND::default(), PCWSTR(b.as_ptr()), PCWSTR(t.as_ptr()), flags);
    }
}

#[cfg(not(windows))]
fn show_notice(_title: &str, _body: &str, _warn: bool) {}

/// Attempts to flip the first physical webcam via DirectShow `IAMVideoControl`.
/// Returns the original flags on success so they can be restored cleanly.
#[cfg(windows)]
fn try_hardware_flip(enable: bool, restore_flags: Option<i32>) -> Result<i32, String> {
    use windows::core::{Interface, GUID};
    use windows::Win32::Media::DirectShow::{
        IAMVideoControl, IBaseFilter, ICreateDevEnum, PINDIR_OUTPUT,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, IEnumMoniker, IMoniker, CLSCTX_INPROC_SERVER,
    };

    // CLSID_SystemDeviceEnum = {62BE5D10-60EB-11d0-BD3B-00A0C911CE86}
    const CLSID_SYSTEM_DEVICE_ENUM: GUID =
        GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
    // CLSID_VideoInputDeviceCategory = {860BB310-5D01-11d0-BD3B-00A0C911CE86}
    const CLSID_VIDEO_INPUT_DEVICE_CATEGORY: GUID =
        GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);

    unsafe {
        let dev_enum: ICreateDevEnum =
            CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("SystemDeviceEnum: {e}"))?;

        let mut enum_moniker: Option<IEnumMoniker> = None;
        dev_enum
            .CreateClassEnumerator(&CLSID_VIDEO_INPUT_DEVICE_CATEGORY, &mut enum_moniker, 0)
            .map_err(|e| format!("VideoInputDeviceCategory: {e}"))?;
        let Some(enum_moniker) = enum_moniker else {
            return Err("No camera found".into());
        };

        let mut monikers: [Option<IMoniker>; 1] = [None];
        let mut fetched = 0u32;
        while enum_moniker.Next(&mut monikers, Some(&mut fetched)).is_ok() && fetched > 0 {
            let Some(moniker) = monikers[0].take() else {
                break;
            };
            let filter: IBaseFilter = match moniker.BindToObject(None, None) {
                Ok(f) => f,
                Err(_) => continue,
            };
            let Ok(vc) = filter.cast::<IAMVideoControl>() else {
                continue;
            };
            let Ok(pins) = filter.EnumPins() else {
                continue;
            };
            let mut pin_arr = [None];
            let mut pin_fetched = 0u32;
            while pins.Next(&mut pin_arr, Some(&mut pin_fetched)).is_ok() && pin_fetched > 0 {
                let Some(pin) = pin_arr[0].take() else {
                    break;
                };
                if pin.QueryDirection().ok() != Some(PINDIR_OUTPUT) {
                    continue;
                }
                let Ok(caps) = vc.GetCaps(&pin) else {
                    continue;
                };
                if (caps & VIDEO_CONTROL_FLAG_FLIP_HORIZONTAL) == 0 {
                    continue;
                }
                let orig = vc.GetMode(&pin).unwrap_or(0);
                let target = if let Some(r) = restore_flags {
                    r
                } else if enable {
                    orig ^ VIDEO_CONTROL_FLAG_FLIP_HORIZONTAL
                } else {
                    orig & !VIDEO_CONTROL_FLAG_FLIP_HORIZONTAL
                };
                if vc.SetMode(&pin, target).is_ok() {
                    return Ok(orig);
                }
            }
        }
        Err("Driver does not expose hardware FlipHorizontal".into())
    }
}

/// Checks if `vcontrol_vcam.dll` is registered in `HKLM\SOFTWARE\Classes\CLSID\...`
/// and points to an existing DLL; if not, registers it via elevated `regsvr32 /s`.
#[cfg(windows)]
fn ensure_vcam_registered() -> Result<(), String> {
    use std::path::PathBuf;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
        REG_VALUE_TYPE,
    };
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .ok_or_else(|| "Cannot resolve executable directory".to_string())?;
    let dll_path = exe_dir.join("vcontrol_vcam.dll");
    if !dll_path.is_file() {
        return Err(format!(
            "vcontrol_vcam.dll not found next to vcontrol-ui.exe ({})",
            dll_path.display()
        ));
    }

    // Check existing HKLM registration
    let subkey = to_wide_null(&format!(
        "SOFTWARE\\Classes\\CLSID\\{VCAM_CLSID_STR}\\InprocServer32"
    ));
    let mut already_ok = false;
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let mut buf = [0u16; 512];
            let mut bytes = (buf.len() * 2) as u32;
            let mut kind = REG_VALUE_TYPE(0);
            if RegQueryValueExW(
                hkey,
                PCWSTR::null(),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut bytes),
            )
            .is_ok()
                && kind == REG_SZ
            {
                let len = (bytes as usize / 2).saturating_sub(1);
                let reg_path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
                if reg_path == dll_path {
                    already_ok = true;
                }
            }
            let _ = RegCloseKey(hkey);
        }
    }
    if already_ok {
        return Ok(());
    }

    // One-time elevated regsvr32 /s
    let verb = to_wide_null("runas");
    let file = to_wide_null("regsvr32.exe");
    let params = to_wide_null(&format!("/s \"{}\"", dll_path.display()));
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut sei)
            .map_err(|e| format!("UAC / regsvr32 cancelled or failed: {e}"))?;
        if !sei.hProcess.is_invalid() {
            let _ = WaitForSingleObject(sei.hProcess, INFINITE);
            let _ = windows::Win32::Foundation::CloseHandle(sei.hProcess);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn start_virtual_camera(
) -> Result<windows::Win32::Media::MediaFoundation::IMFVirtualCamera, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Media::MediaFoundation::{
        MFCreateVirtualCamera, MFStartup, MFVirtualCameraAccess_CurrentUser,
        MFVirtualCameraLifetime_Session, MFVirtualCameraType_SoftwareCameraSource, MF_VERSION,
    };

    ensure_vcam_registered()?;

    let friendly = to_wide_null(VCAM_FRIENDLY_NAME);
    let clsid = to_wide_null(VCAM_CLSID_STR);
    unsafe {
        MFStartup(MF_VERSION, 0).map_err(|e| format!("MFStartup: {e}"))?;
        let result = MFCreateVirtualCamera(
            MFVirtualCameraType_SoftwareCameraSource,
            MFVirtualCameraLifetime_Session,
            MFVirtualCameraAccess_CurrentUser,
            PCWSTR(friendly.as_ptr()),
            PCWSTR(clsid.as_ptr()),
            None,
        )
        .map_err(|e| format!("MFCreateVirtualCamera (Windows 11 required): {e}"))
        .and_then(|vcam| {
            if let Err(e) = vcam.Start(None) {
                let _ = vcam.Remove();
                return Err(format!("IMFVirtualCamera::Start: {e}"));
            }
            Ok(vcam)
        });
        if result.is_err() {
            let _ = windows::Win32::Media::MediaFoundation::MFShutdown();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::UiSettings;

    #[test]
    fn demo_mode_toggles_cleanly_without_touching_hardware() {
        let mut cam = WebcamMirror::default();
        assert!(!cam.is_enabled());
        let st = AppState::new(true, UiSettings::default(), false);
        cam.toggle(&st);
        assert!(cam.is_enabled());
        cam.toggle(&st);
        assert!(!cam.is_enabled());
    }

    #[test]
    fn all_twelve_languages_have_webcam_mirror_strings() {
        for lang in Lang::ALL {
            assert!(!l10n::webcam_title(lang).is_empty());
            assert!(!l10n::webcam_hw_enabled(lang).is_empty());
            assert!(!l10n::webcam_vcam_enabled(lang).is_empty());
            assert!(!l10n::webcam_disabled(lang).is_empty());
            assert!(l10n::webcam_failed(lang, "err").contains("err"));
        }
    }
}
