//! OMEN key toggle listener.
//!
//! Contract defined in `docs/SERVICE.md` (Section 3):
//! `VControlSvc` listens to `root\wmi:hpqBEvnt` (`EventID=29, EventData=8613`)
//! and signals the auto-reset named event `Global\VControlOmenKeyEvent` with
//! `SYNCHRONIZE` (0x00100000) granted to Interactive Users (`IU`).

use std::thread::{self, JoinHandle};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
    SYNCHRONIZATION_SYNCHRONIZE,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Posted to the main window when the service signals an OMEN key press.
pub const WM_APP_OMEN_TOGGLE: u32 = WM_APP + 2;

/// Exact cross-session auto-reset Win32 Event name documented in `docs/SERVICE.md`.
pub const OMEN_KEY_EVENT_NAME: &str = r"Global\VControlOmenKeyEvent";

const RETRY_INTERVAL_MS: u32 = 3_000;
const DEBOUNCE_MS: u32 = 200;

pub struct OmenKeyListener {
    #[cfg(windows)]
    stop_event: HANDLE,
    worker: Option<JoinHandle<()>>,
}

impl OmenKeyListener {
    pub fn start(hwnd_raw: isize) -> Option<Self> {
        #[cfg(windows)]
        {
            let stop_event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
            let stop_raw = stop_event.0 as isize;
            let worker = thread::Builder::new()
                .name("vcontrol-omen-key".into())
                .spawn(move || listener_loop(hwnd_raw, stop_raw))
                .ok()?;
            Some(Self {
                stop_event,
                worker: Some(worker),
            })
        }
        #[cfg(not(windows))]
        {
            let _ = hwnd_raw;
            None
        }
    }

    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        unsafe {
            let _ = SetEvent(self.stop_event);
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        #[cfg(windows)]
        unsafe {
            if !self.stop_event.is_invalid() && self.stop_event != HANDLE::default() {
                let _ = CloseHandle(self.stop_event);
                self.stop_event = HANDLE::default();
            }
        }
    }
}

impl Drop for OmenKeyListener {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
fn listener_loop(hwnd_raw: isize, stop_raw: isize) {
    let stop_event = HANDLE(stop_raw as *mut std::ffi::c_void);
    let event_wide: Vec<u16> = OMEN_KEY_EVENT_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    loop {
        let omen_handle = unsafe {
            OpenEventW(
                SYNCHRONIZATION_SYNCHRONIZE,
                false,
                PCWSTR(event_wide.as_ptr()),
            )
        };

        let Ok(omen_event) = omen_handle else {
            // Service not running or event not yet created; sleep interruptibly.
            let wait = unsafe { WaitForSingleObject(stop_event, RETRY_INTERVAL_MS) };
            if wait == WAIT_OBJECT_0 {
                break;
            }
            continue;
        };

        // Wait on either shutdown or the OMEN key signal.
        let handles = [stop_event, omen_event];
        loop {
            let wait = unsafe { WaitForMultipleObjects(&handles, false, u32::MAX) };
            if wait == WAIT_OBJECT_0 {
                unsafe {
                    let _ = CloseHandle(omen_event);
                }
                return;
            }
            if wait == windows::Win32::Foundation::WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                unsafe {
                    if hwnd_raw != 0 {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut std::ffi::c_void),
                            WM_APP_OMEN_TOGGLE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                // Brief debounce so a manual-reset or double-signalled event does not flutter.
                let debounce = unsafe { WaitForSingleObject(stop_event, DEBOUNCE_MS) };
                if debounce == WAIT_OBJECT_0 {
                    unsafe {
                        let _ = CloseHandle(omen_event);
                    }
                    return;
                }
            } else if wait != WAIT_TIMEOUT {
                // Unexpected wait error; reopen the event after a pause.
                break;
            }
        }

        unsafe {
            let _ = CloseHandle(omen_event);
        }
        let wait = unsafe { WaitForSingleObject(stop_event, RETRY_INTERVAL_MS) };
        if wait == WAIT_OBJECT_0 {
            break;
        }
    }
}
