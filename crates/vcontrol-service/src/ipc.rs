//! ACL-hardened Named Pipe IPC server (`\\.\pipe\vcontrol-ipc`).
//!
//! Security properties:
//! - `FILE_FLAG_FIRST_PIPE_INSTANCE` + `nMaxInstances = 1`: only one server
//!   instance can ever own the pipe name (prevents pipe squatting).
//! - `PIPE_REJECT_REMOTE_CLIENTS` + explicit SDDL denying `NU` (Network).
//! - `SYSTEM` and `Administrators` Full Control, `Interactive Users` Read/Write.
//! - Requests strictly bounded by `protocol::MAX_REQUEST_BYTES` (4096 bytes).
//! - Overlapped I/O with a shutdown event for immediate, clean service stop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vcontrol_core::protocol::{self, ErrorCode, MAX_REQUEST_BYTES, Request, Response};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FlushFileBuffers, PIPE_ACCESS_DUPLEX,
    ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};

use crate::security::{OwnedSecurityDescriptor, PIPE_SDDL, to_wide_null};

/// Shutdown signal backed by an atomic flag + Win32 manual-reset event so
/// overlapped pipe I/O wakes up immediately.
pub struct ShutdownSignal {
    flag: Arc<AtomicBool>,
    event: HANDLE,
}

// SAFETY: Win32 manual-reset event HANDLEs are thread-safe.
unsafe impl Send for ShutdownSignal {}
unsafe impl Sync for ShutdownSignal {}

impl ShutdownSignal {
    pub fn new() -> Result<Self, String> {
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map_err(|e| format!("CreateEventW(shutdown) failed: {e}"))?;
        Ok(Self {
            flag: Arc::new(AtomicBool::new(false)),
            event,
        })
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        self.flag.clone()
    }

    pub fn is_triggered(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    pub fn trigger(&self) {
        self.flag.store(true, Ordering::Release);
        unsafe {
            let _ = SetEvent(self.event);
        }
    }

    pub fn event_handle(&self) -> HANDLE {
        self.event
    }
}

impl Drop for ShutdownSignal {
    fn drop(&mut self) {
        if !self.event.is_invalid() && !self.event.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.event);
            }
        }
    }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Parses one line of JSON IPC input while enforcing `MAX_REQUEST_BYTES`.
pub fn parse_request_line(line: &[u8]) -> Result<Request, (ErrorCode, String)> {
    if line.len() > MAX_REQUEST_BYTES {
        return Err((
            ErrorCode::BadRequest,
            format!("request exceeds MAX_REQUEST_BYTES ({MAX_REQUEST_BYTES})"),
        ));
    }
    let text = std::str::from_utf8(line)
        .map_err(|_| (ErrorCode::BadRequest, "request is not valid UTF-8".into()))?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err((ErrorCode::BadRequest, "empty request".into()));
    }
    serde_json::from_str::<Request>(trimmed)
        .map_err(|e| (ErrorCode::BadRequest, format!("invalid request JSON: {e}")))
}

/// Runs the single-instance named pipe server loop until `shutdown` is triggered.
pub fn run_pipe_server<F>(shutdown: Arc<ShutdownSignal>, handler: F) -> Result<(), String>
where
    F: Fn(Request) -> Response + Send + Sync,
{
    let sd = OwnedSecurityDescriptor::from_sddl(PIPE_SDDL)?;
    let sa = sd.as_security_attributes();
    let wide_pipe = to_wide_null(protocol::PIPE_NAME);

    let pipe_handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide_pipe.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1, // Single server instance combined with FILE_FLAG_FIRST_PIPE_INSTANCE prevents squatting.
            65536,
            (MAX_REQUEST_BYTES * 2) as u32,
            0,
            Some(&sa),
        )
    };
    if pipe_handle == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        return Err(format!(
            "CreateNamedPipeW({}) failed with Win32 error {} (is another instance already running?)",
            protocol::PIPE_NAME,
            err.0
        ));
    }
    let pipe = HandleGuard(pipe_handle);

    let io_event_raw = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|e| format!("CreateEventW(pipe io) failed: {e}"))?;
    let io_event = HandleGuard(io_event_raw);

    while !shutdown.is_triggered() {
        if !wait_for_client(pipe.0, io_event.0, shutdown.event_handle())? {
            break;
        }

        handle_client_session(pipe.0, io_event.0, &shutdown, &handler);

        unsafe {
            let _ = FlushFileBuffers(pipe.0);
            let _ = DisconnectNamedPipe(pipe.0);
        }
    }

    Ok(())
}

fn wait_for_client(pipe: HANDLE, io_event: HANDLE, shutdown_event: HANDLE) -> Result<bool, String> {
    unsafe {
        let _ = ResetEvent(io_event);
        let mut overlapped = OVERLAPPED {
            hEvent: io_event,
            ..Default::default()
        };
        let res = ConnectNamedPipe(pipe, Some(&mut overlapped));
        match res {
            Ok(()) => Ok(true),
            Err(e) => {
                let code = GetLastError();
                if code == ERROR_PIPE_CONNECTED {
                    Ok(true)
                } else if code == ERROR_IO_PENDING {
                    let handles = [io_event, shutdown_event];
                    let waited = WaitForMultipleObjects(&handles, false, INFINITE);
                    if waited == WAIT_OBJECT_0 {
                        let mut transferred = 0u32;
                        GetOverlappedResult(pipe, &overlapped, &mut transferred, false)
                            .map_err(|err| format!("ConnectNamedPipe overlapped failed: {err}"))?;
                        Ok(true)
                    } else {
                        let _ = CancelIoEx(pipe, Some(&overlapped));
                        Ok(false)
                    }
                } else {
                    Err(format!("ConnectNamedPipe failed: {e}"))
                }
            }
        }
    }
}

fn handle_client_session<F>(
    pipe: HANDLE,
    io_event: HANDLE,
    shutdown: &ShutdownSignal,
    handler: &F,
) where
    F: Fn(Request) -> Response,
{
    let mut pending = Vec::<u8>::with_capacity(512);
    let mut chunk = [0u8; 512];

    while !shutdown.is_triggered() {
        let n = match read_overlapped(pipe, io_event, shutdown.event_handle(), &mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };

        for &byte in &chunk[..n] {
            if byte == b'\n' {
                let resp = match parse_request_line(&pending) {
                    Ok(req) => handler(req),
                    Err((code, message)) => Response::Error { code, message },
                };
                pending.clear();
                if write_response_line(pipe, io_event, shutdown.event_handle(), &resp).is_err() {
                    return;
                }
            } else {
                pending.push(byte);
                if pending.len() > MAX_REQUEST_BYTES {
                    let resp = Response::Error {
                        code: ErrorCode::BadRequest,
                        message: format!("request exceeds MAX_REQUEST_BYTES ({MAX_REQUEST_BYTES})"),
                    };
                    let _ = write_response_line(pipe, io_event, shutdown.event_handle(), &resp);
                    // Disconnect oversized/abusive client immediately.
                    return;
                }
            }
        }
    }
}

fn read_overlapped(
    pipe: HANDLE,
    io_event: HANDLE,
    shutdown_event: HANDLE,
    buf: &mut [u8],
) -> Result<usize, ()> {
    unsafe {
        let _ = ResetEvent(io_event);
        let mut overlapped = OVERLAPPED {
            hEvent: io_event,
            ..Default::default()
        };
        let mut read = 0u32;
        let res = ReadFile(pipe, Some(buf), Some(&mut read), Some(&mut overlapped));
        match res {
            Ok(()) => Ok(read as usize),
            Err(_) => {
                let err = GetLastError();
                if err == ERROR_IO_PENDING {
                    let handles = [io_event, shutdown_event];
                    let waited = WaitForMultipleObjects(&handles, false, INFINITE);
                    if waited == WAIT_OBJECT_0 {
                        let mut transferred = 0u32;
                        if GetOverlappedResult(pipe, &overlapped, &mut transferred, false).is_ok() {
                            Ok(transferred as usize)
                        } else {
                            Err(())
                        }
                    } else {
                        let _ = CancelIoEx(pipe, Some(&overlapped));
                        Err(())
                    }
                } else if err == ERROR_BROKEN_PIPE {
                    Ok(0)
                } else {
                    Err(())
                }
            }
        }
    }
}

fn write_response_line(
    pipe: HANDLE,
    io_event: HANDLE,
    shutdown_event: HANDLE,
    resp: &Response,
) -> Result<(), ()> {
    let mut line = serde_json::to_vec(resp).map_err(|_| ())?;
    line.push(b'\n');

    let mut written_total = 0usize;
    while written_total < line.len() {
        let slice = &line[written_total..];
        unsafe {
            let _ = ResetEvent(io_event);
            let mut overlapped = OVERLAPPED {
                hEvent: io_event,
                ..Default::default()
            };
            let mut written = 0u32;
            let res = WriteFile(pipe, Some(slice), Some(&mut written), Some(&mut overlapped));
            match res {
                Ok(()) => written_total += written as usize,
                Err(_) => {
                    let err = GetLastError();
                    if err == ERROR_IO_PENDING {
                        let handles = [io_event, shutdown_event];
                        let waited = WaitForMultipleObjects(&handles, false, INFINITE);
                        if waited == WAIT_OBJECT_0 {
                            let mut transferred = 0u32;
                            if GetOverlappedResult(pipe, &overlapped, &mut transferred, false)
                                .is_ok()
                            {
                                written_total += transferred as usize;
                            } else {
                                return Err(());
                            }
                        } else {
                            let _ = CancelIoEx(pipe, Some(&overlapped));
                            return Err(());
                        }
                    } else {
                        return Err(());
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_max_request_bytes_and_valid_json() {
        let ok = parse_request_line(br#"{"cmd":"GetStatus"}"#);
        assert_eq!(ok.unwrap(), Request::GetStatus);

        let oversized = vec![b' '; MAX_REQUEST_BYTES + 1];
        assert_eq!(parse_request_line(&oversized).unwrap_err().0, ErrorCode::BadRequest);

        let unknown = parse_request_line(br#"{"cmd":"RawWmi"}"#);
        assert_eq!(unknown.unwrap_err().0, ErrorCode::BadRequest);
    }
}
