//! Win32 helpers: single-instance mutex, clipboard, URL opening, working-set trim,
//! per-user Windows startup (HKCU Run, no elevation), and AC/battery power status.

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, HGLOBAL, HWND, LPARAM,
    WPARAM,
};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
#[cfg(windows)]
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
#[cfg(windows)]
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SW_SHOWNORMAL, WM_APP};

pub const WM_APP_WAKE_INSTANCE: u32 = WM_APP + 3;
pub const WM_APP_SHUTDOWN_ALL: u32 = WM_APP + 4;
pub const WINDOW_CLASS_NAME: &str = "VControlUiWindowClass";
pub const WINDOW_CLASS_NAME_DEMO: &str = "VControlUiWindowClassDemo";

const MUTEX_NAME: &str = r"Local\VControlUiSingleInstance";
const MUTEX_NAME_DEMO: &str = r"Local\VControlUiSingleInstanceDemo";

const RUN_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_REG_VALUE: &str = "V-Control";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery(Option<u8>),
    Unknown,
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: HANDLE,
}

impl SingleInstanceGuard {
    /// Attempts to acquire the single-instance mutex.
    /// Serialize headless shutdown with normal startup. Never run a second shutdown
    /// behind a live UI, even if Windows denies delivery of the message.
    pub fn acquire(demo_mode: bool, message: Option<u32>) -> Result<Option<Self>, String> {
        #[cfg(windows)]
        unsafe {
            let mutex_name = if demo_mode {
                MUTEX_NAME_DEMO
            } else {
                MUTEX_NAME
            };
            let wide = to_wide_null(mutex_name);
            let handle =
                CreateMutexW(None, false, PCWSTR(wide.as_ptr())).map_err(|e| e.to_string())?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                if let Some(message) = message {
                    signal_existing_instance(demo_mode, message)?;
                }
                return Ok(None);
            }
            Ok(Some(Self { handle }))
        }
        #[cfg(not(windows))]
        {
            let _ = demo_mode;
            Ok(Some(Self {}))
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if !self.handle.is_invalid() && self.handle != HANDLE::default() {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
fn signal_existing_instance(demo_mode: bool, message: u32) -> Result<(), String> {
    let class_name = if demo_mode {
        WINDOW_CLASS_NAME_DEMO
    } else {
        WINDOW_CLASS_NAME
    };
    let class_wide = to_wide_null(class_name);
    // Another process may have acquired the mutex just before CreateWindowExW.
    for _ in 0..40 {
        unsafe {
            if let Ok(hwnd) = FindWindowW(PCWSTR(class_wide.as_ptr()), PCWSTR::null()) {
                return PostMessageW(hwnd, message, WPARAM(0), LPARAM(0))
                    .map_err(|e| e.to_string());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("V-Control window unavailable".into())
}

pub fn lifecycle() -> Result<vcontrol_core::protocol::LifecycleState, String> {
    use vcontrol_core::protocol::{HEARTBEAT_FILE, LIFECYCLE_FILE};
    let path = std::env::var_os("ProgramData")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\ProgramData".into())
        .join(HEARTBEAT_FILE)
        .with_file_name(LIFECYCLE_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn warning(hwnd: HWND, message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND,
    };
    let text = to_wide_null(message);
    unsafe {
        MessageBoxW(
            hwnd,
            PCWSTR(text.as_ptr()),
            windows::core::w!("V-Control"),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

/// Copies UTF-8 text to the Windows clipboard as CF_UNICODETEXT.
pub fn copy_text_to_clipboard(hwnd: HWND, text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    let wide = to_wide_null(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(hwnd).is_err() {
            return false;
        }
        let _ = EmptyClipboard();

        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };

        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);

        let ok = SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_ok();
        let _ = CloseClipboard();
        let _ = HGLOBAL(hmem.0);
        ok
    }
}

/// Opens an https:// URL in the user's default browser.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    let verb = to_wide_null("open");
    let target = to_wide_null(url);
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Hints Windows to trim unused working set pages (especially useful when minimized to tray).
pub fn trim_working_set() {
    unsafe {
        let proc = GetCurrentProcess();
        let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
    }
}

/// Returns current process working set in bytes.
pub fn working_set_bytes() -> u64 {
    unsafe {
        let proc = GetCurrentProcess();
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(
            proc,
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok()
        {
            pmc.WorkingSetSize as u64
        } else {
            0
        }
    }
}

/// Queries current AC vs battery power state without elevation.
pub fn query_power_source() -> PowerSource {
    #[cfg(windows)]
    unsafe {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut sps).is_ok() {
            match sps.ACLineStatus {
                1 => PowerSource::Ac,
                0 => {
                    let pct = if sps.BatteryLifePercent <= 100 {
                        Some(sps.BatteryLifePercent)
                    } else {
                        None
                    };
                    PowerSource::Battery(pct)
                }
                _ => PowerSource::Unknown,
            }
        } else {
            PowerSource::Unknown
        }
    }
    #[cfg(not(windows))]
    {
        PowerSource::Unknown
    }
}

/// Reads per-user HKCU Run registration without elevation.
pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    unsafe {
        let subkey = to_wide_null(RUN_REG_SUBKEY);
        let value_name = to_wide_null(RUN_REG_VALUE);
        let mut hkey = HKEY::default();
        let res = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        );
        if res != ERROR_SUCCESS {
            return false;
        }
        let mut size = 0u32;
        let query = RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        query == ERROR_SUCCESS && size > 2
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Enables or disables per-user Start with Windows via HKCU\...\Run (never requires elevation).
pub fn set_start_with_windows(enabled: bool, start_minimized: bool) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        let subkey = to_wide_null(RUN_REG_SUBKEY);
        let value_name = to_wide_null(RUN_REG_VALUE);
        let mut hkey = HKEY::default();
        let res = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        );
        if res != ERROR_SUCCESS {
            return Err(format!("HKCU Run key open failed ({})", res.0));
        }

        let outcome = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd = if start_minimized {
                format!("\"{}\" --minimized", exe.display())
            } else {
                format!("\"{}\"", exe.display())
            };
            let wide = to_wide_null(&cmd);
            let bytes = std::slice::from_raw_parts(
                wide.as_ptr() as *const u8,
                wide.len() * std::mem::size_of::<u16>(),
            );
            let wr = RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes));
            if wr == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW failed ({})", wr.0))
            }
        } else {
            let del = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            // ERROR_FILE_NOT_FOUND (2) is fine when already removed
            if del == ERROR_SUCCESS || del.0 == 2 {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed ({})", del.0))
            }
        };

        let _ = RegCloseKey(hkey);
        outcome
    }
    #[cfg(not(windows))]
    {
        let _ = (enabled, start_minimized);
        Ok(())
    }
}
