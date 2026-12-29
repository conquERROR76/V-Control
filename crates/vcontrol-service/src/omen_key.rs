//! OMEN key WMI event listener (`root\wmi:hpqBEvnt`, `EventID=29, EventData=8613`).
//!
//! Because `VControlSvc` runs in Session 0 and cannot interact with user desktops,
//! it creates the named auto-reset event `Global\VControlOmenKeyEvent` with a safe
//! DACL (`SYSTEM` + `Administrators` full, `Interactive Users` `SYNCHRONIZE` only,
//! `Network` denied) and signals it whenever the OMEN key is pressed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{BSTR, PCWSTR, VARIANT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, RPC_E_TOO_LATE};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoInitializeSecurity, CoUninitialize, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::System::Variant::VariantToUInt32;
use windows::Win32::System::Wmi::{WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY};

use crate::security::{OMEN_EVENT_SDDL, OMEN_KEY_EVENT_NAME, OwnedSecurityDescriptor, to_wide_null};
use crate::wmi::connect_wmi;

const OMEN_EVENT_ID: u32 = 29;
const OMEN_EVENT_DATA: u32 = 8613;
const DEBOUNCE_WINDOW: Duration = Duration::from_millis(350);

struct SendHandle(HANDLE);
// SAFETY: Win32 kernel event HANDLEs are thread-safe and valid across threads until closed.
unsafe impl Send for SendHandle {}

impl Drop for SendHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub struct OmenKeyListener {
    handle: Option<JoinHandle<()>>,
}

impl OmenKeyListener {
    /// Starts the background WMI listener for `hpqBEvnt` and creates
    /// `Global\VControlOmenKeyEvent`. Failures (such as running non-elevated in
    /// dev mode without `SeCreateGlobalPrivilege`) are handled gracefully so the
    /// rest of the service keeps operating.
    pub fn start(shutdown: Arc<AtomicBool>) -> Self {
        let event_handle = create_omen_key_event().ok().map(SendHandle);

        let handle = thread::Builder::new()
            .name("vcontrol-omen-key".into())
            .spawn(move || {
                let Some(event_handle) = event_handle else {
                    eprintln!(
                        "vcontrol-service: could not create {OMEN_KEY_EVENT_NAME} (requires elevation/LocalSystem); OMEN key signaling inactive"
                    );
                    return;
                };
                listener_loop(shutdown, event_handle);
            })
            .ok();

        Self { handle }
    }

    pub fn join(mut self) {
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn create_omen_key_event() -> Result<HANDLE, String> {
    let sd = OwnedSecurityDescriptor::from_sddl(OMEN_EVENT_SDDL)?;
    let sa = sd.as_security_attributes();
    let wide_name = to_wide_null(OMEN_KEY_EVENT_NAME);
    // SAFETY: Auto-reset, initially non-signaled named event with explicit safe DACL.
    unsafe {
        CreateEventW(Some(&sa), false, false, PCWSTR(wide_name.as_ptr()))
            .map_err(|e| format!("CreateEventW({OMEN_KEY_EVENT_NAME}) failed: {e}"))
    }
}

fn listener_loop(shutdown: Arc<AtomicBool>, event_handle: SendHandle) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    if com_ok {
        unsafe {
            let res = CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            );
            if let Err(e) = res {
                if e.code() != RPC_E_TOO_LATE {
                    // Proxy blanket is applied inside connect_wmi.
                }
            }
        }
    }

    let mut last_signal: Option<Instant> = None;

    while !shutdown.load(Ordering::Acquire) {
        let Ok(svc) = connect_wmi(r"root\wmi") else {
            sleep_interruptible(&shutdown, Duration::from_secs(5));
            continue;
        };

        let query = format!(
            "SELECT * FROM hpqBEvnt WHERE EventID = {OMEN_EVENT_ID} AND EventData = {OMEN_EVENT_DATA}"
        );

        let enumerator = unsafe {
            svc.ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from(query.as_str()),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
        };

        let Ok(enumerator) = enumerator else {
            sleep_interruptible(&shutdown, Duration::from_secs(10));
            continue;
        };

        while !shutdown.load(Ordering::Acquire) {
            let mut objs = [None];
            let mut returned = 0u32;
            let hr = unsafe { enumerator.Next(500, &mut objs, &mut returned) };
            if hr.is_err() {
                // Reconnect if WMI event subscription drops (e.g. after WMI restart).
                break;
            }
            if returned == 0 {
                continue;
            }
            let Some(obj) = objs[0].take() else {
                continue;
            };

            let mut ev_id = VARIANT::default();
            let mut ev_data = VARIANT::default();
            let id_ok = unsafe {
                obj.Get(windows::core::w!("EventID"), 0, &mut ev_id, None, None)
                    .is_ok()
            };
            let data_ok = unsafe {
                obj.Get(windows::core::w!("EventData"), 0, &mut ev_data, None, None)
                    .is_ok()
            };
            let id = if id_ok {
                unsafe { VariantToUInt32(&ev_id).unwrap_or(0) }
            } else {
                0
            };
            let data = if data_ok {
                unsafe { VariantToUInt32(&ev_data).unwrap_or(0) }
            } else {
                0
            };

            if id == OMEN_EVENT_ID && data == OMEN_EVENT_DATA {
                let debounced = last_signal.is_some_and(|t| t.elapsed() < DEBOUNCE_WINDOW);
                if !debounced {
                    last_signal = Some(Instant::now());
                    // SAFETY: `event_handle.0` is a valid kernel event handle owned by this thread.
                    unsafe {
                        let _ = SetEvent(event_handle.0);
                    }
                }
            }
        }
    }

    if com_ok {
        unsafe {
            CoUninitialize();
        }
    }
}

fn sleep_interruptible(shutdown: &AtomicBool, total: Duration) {
    let mut remaining = total;
    while remaining > Duration::ZERO && !shutdown.load(Ordering::Acquire) {
        let step = remaining.min(Duration::from_millis(250));
        thread::sleep(step);
        remaining = remaining.saturating_sub(step);
    }
}
