//! Serialize BIOS mailbox access across the service, elevated tools and watchdog.
use std::ffi::c_void;
use std::marker::PhantomData;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, owned: i32, name: *const u16) -> RawHandle;
    fn WaitForSingleObject(handle: RawHandle, timeout_ms: u32) -> u32;
    fn ReleaseMutex(handle: RawHandle) -> i32;
}

/// Only the acquiring thread may release a Windows mutex.
pub struct WmiLock(OwnedHandle, PhantomData<*mut ()>);

impl WmiLock {
    pub fn acquire() -> Result<Self, String> {
        const WAIT_OBJECT_0: u32 = 0;
        const WAIT_ABANDONED: u32 = 0x80;
        const WAIT_TIMEOUT: u32 = 258;
        let name: Vec<u16> = r"Global\VControlWmiLock"
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: The name is NUL-terminated, and the non-null handle is owned
        // here until drop. Bound contention below the workers' 3s RPC timeout.
        unsafe {
            let raw = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if raw.is_null() {
                return Err(format!("WMI mutex: {}", std::io::Error::last_os_error()));
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            match WaitForSingleObject(raw, 2000) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle, PhantomData)),
                WAIT_TIMEOUT => Err("WMI mutex timed out".into()),
                _ => Err(format!(
                    "WMI mutex wait: {}",
                    std::io::Error::last_os_error()
                )),
            }
        }
    }
}

impl Drop for WmiLock {
    fn drop(&mut self) {
        // SAFETY: Construction requires successful acquisition on this thread.
        unsafe { ReleaseMutex(self.0.as_raw_handle()) };
    }
}
