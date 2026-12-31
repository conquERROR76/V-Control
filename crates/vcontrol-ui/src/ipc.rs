//! Off-UI-thread Named Pipe IPC client talking to `vcontrol-service` over
//! `protocol::PIPE_NAME` using newline-delimited JSON with strict timeouts and
//! server-owner verification (SYSTEM or Administrators).

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use vcontrol_core::protocol::{self, ErrorCode, Request, Response, Status};

use crate::demo::DemoBackend;
use crate::win_util;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE,
    ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_PIPE_BUSY,
    ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, GENERIC_READ, GENERIC_WRITE,
    HANDLE, HLOCAL, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
#[cfg(windows)]
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
#[cfg(windows)]
use windows::Win32::Security::{
    CreateWellKnownSid, EqualSid, WinBuiltinAdministratorsSid, WinLocalSystemSid,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_MAX_SID_SIZE,
};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE, OPEN_EXISTING,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
#[cfg(windows)]
use windows::Win32::System::Pipes::WaitNamedPipeW;
#[cfg(windows)]
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceConfigW, QueryServiceStatus,
    StartServiceW, QUERY_SERVICE_CONFIGW, SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_AUTO_START,
    SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
    SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STOPPED,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{CreateEventW, GetExitCodeProcess, WaitForSingleObject};
#[cfg(windows)]
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_HIDE, WM_APP};

pub const WM_APP_IPC_EVENT: u32 = WM_APP + 1;

const CONNECT_TIMEOUT_MS: u32 = 1_500;
const IO_TIMEOUT_MS: u32 = 3_500;
const PROBE_TIMEOUT_MS: u32 = 12_000;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const SERVICE_NAME: &str = "VControlSvc";
const WATCHDOG_SERVICE_NAME: &str = "VControlWatchdog";
const SILENT_AUTOSTART_COOLDOWN: Duration = Duration::from_secs(6);
const PIPE_WAKE_WAIT: Duration = Duration::from_millis(3_500);
const ELEVATED_HELPER_TIMEOUT_MS: u32 = 45_000;
const SHUTDOWN_TIMEOUT_MS: u32 = 30_000;
const SERVICE_STOP_WAIT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionTag {
    SetMode,
    SetFans,
    ApplyProfile,
    SetKeyboard,
    SetGpuPower,
    SetMuxMode,
    DisableService,
    RestoreService,
    DisableRecommended,
    RollbackAll,
}

pub enum IpcCommand {
    PollStatus,
    EnsureServiceRunning,
    RunAction { tag: ActionTag, request: Request },
    DisableRecommended { names: Vec<String> },
    RunProbe,
    DemoSetOverride(bool),
    DemoSetLocked(bool),
    Shutdown,
}

#[derive(Debug)]
pub enum IpcEvent {
    StatusUpdated(Status),
    /// The autostart preference saved before the service resumed.
    StartupFinished(Result<Option<bool>, String>),
    ServiceNotRunning(String),
    SecurityRejected(String),
    TransportError(String),
    ActionFinished {
        tag: ActionTag,
        result: Result<(), (Option<ErrorCode>, String)>,
        refreshed_status: Option<Status>,
    },
    ProbeFinished(Result<serde_json::Value, String>),
}

#[derive(Debug)]
enum PipeError {
    ServiceNotRunning(String),
    SecurityRejected(String),
    Timeout(String),
    Protocol(String),
    Os(String),
}

pub struct IpcClient {
    tx: mpsc::Sender<IpcCommand>,
    inbox: Arc<Mutex<VecDeque<IpcEvent>>>,
    worker: Option<JoinHandle<()>>,
}

impl IpcClient {
    pub fn start(hwnd_raw: isize, demo_mode: bool) -> Self {
        let (tx, rx) = mpsc::channel::<IpcCommand>();
        let inbox = Arc::new(Mutex::new(VecDeque::new()));
        let inbox_worker = Arc::clone(&inbox);

        let worker = thread::Builder::new()
            .name("vcontrol-ipc".into())
            .spawn(move || worker_loop(hwnd_raw, demo_mode, rx, inbox_worker))
            .expect("spawn vcontrol-ipc worker");

        Self {
            tx,
            inbox,
            worker: Some(worker),
        }
    }

    pub fn send(&self, cmd: IpcCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn drain_events(&self) -> Vec<IpcEvent> {
        let mut out = Vec::new();
        if let Ok(mut guard) = self.inbox.lock() {
            while let Some(ev) = guard.pop_front() {
                out.push(ev);
            }
        }
        out
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(IpcCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for IpcClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn push_event(hwnd_raw: isize, inbox: &Arc<Mutex<VecDeque<IpcEvent>>>, ev: IpcEvent) {
    if let Ok(mut guard) = inbox.lock() {
        guard.push_back(ev);
    }
    #[cfg(windows)]
    unsafe {
        if hwnd_raw != 0 {
            let _ = PostMessageW(
                HWND(hwnd_raw as *mut std::ffi::c_void),
                WM_APP_IPC_EVENT,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

fn worker_loop(
    hwnd_raw: isize,
    demo_mode: bool,
    rx: mpsc::Receiver<IpcCommand>,
    inbox: Arc<Mutex<VecDeque<IpcEvent>>>,
) {
    let mut demo = if demo_mode {
        Some(DemoBackend::new())
    } else {
        None
    };
    let mut last_silent_autostart: Option<Instant> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            IpcCommand::Shutdown => break,
            IpcCommand::DemoSetOverride(active) => {
                if let Some(d) = demo.as_mut() {
                    d.set_override_simulation(active);
                    push_event(hwnd_raw, &inbox, IpcEvent::StatusUpdated(d.status()));
                }
            }
            IpcCommand::DemoSetLocked(locked) => {
                if let Some(d) = demo.as_mut() {
                    d.set_locked_simulation(locked);
                    push_event(hwnd_raw, &inbox, IpcEvent::StatusUpdated(d.status()));
                }
            }
            IpcCommand::PollStatus => {
                let mut res = dispatch(&mut demo, Request::GetStatus, IO_TIMEOUT_MS);
                if matches!(res, Err(PipeError::ServiceNotRunning(_))) && demo.is_none() {
                    let should_try = last_silent_autostart
                        .is_none_or(|t| t.elapsed() >= SILENT_AUTOSTART_COOLDOWN);
                    if should_try {
                        last_silent_autostart = Some(Instant::now());
                        if win_util::lifecycle().is_ok_and(|s| !s.user_shutdown)
                            && start_pair_silently().is_ok()
                        {
                            res = dispatch(&mut demo, Request::GetStatus, IO_TIMEOUT_MS);
                        }
                    }
                }
                emit_status_result(hwnd_raw, &inbox, res);
            }
            IpcCommand::EnsureServiceRunning => {
                if demo.is_none() {
                    let result = ensure_running();
                    push_event(hwnd_raw, &inbox, IpcEvent::StartupFinished(result));
                    last_silent_autostart = Some(Instant::now());
                }
                let res = dispatch(&mut demo, Request::GetStatus, IO_TIMEOUT_MS);
                emit_status_result(hwnd_raw, &inbox, res);
            }
            IpcCommand::RunAction { tag, request } => {
                let action_res = match dispatch(&mut demo, request, IO_TIMEOUT_MS) {
                    Ok(Response::Ok) => Ok(()),
                    Ok(Response::Status(_)) => Ok(()),
                    Ok(Response::Error { code, message }) => Err((Some(code), message)),
                    Ok(_) => Err((None, "Unexpected response from service".into())),
                    Err(e) => Err((None, pipe_error_text(e))),
                };
                let refreshed_status = match dispatch(&mut demo, Request::GetStatus, IO_TIMEOUT_MS)
                {
                    Ok(Response::Status(s)) => Some(s),
                    _ => None,
                };
                push_event(
                    hwnd_raw,
                    &inbox,
                    IpcEvent::ActionFinished {
                        tag,
                        result: action_res,
                        refreshed_status,
                    },
                );
            }
            IpcCommand::DisableRecommended { names } => {
                let mut first_error: Option<(Option<ErrorCode>, String)> = None;
                for name in names {
                    let req = Request::SetHpServiceState {
                        name,
                        disabled: true,
                    };
                    match dispatch(&mut demo, req, IO_TIMEOUT_MS) {
                        Ok(Response::Ok) => {}
                        Ok(Response::Error { code, message }) => {
                            if first_error.is_none() {
                                first_error = Some((Some(code), message));
                            }
                        }
                        Ok(_) => {
                            if first_error.is_none() {
                                first_error = Some((None, "Unexpected service response".into()));
                            }
                        }
                        Err(e) => {
                            if first_error.is_none() {
                                first_error = Some((None, pipe_error_text(e)));
                            }
                            break;
                        }
                    }
                }
                let refreshed_status = match dispatch(&mut demo, Request::GetStatus, IO_TIMEOUT_MS)
                {
                    Ok(Response::Status(s)) => Some(s),
                    _ => None,
                };
                let result = match first_error {
                    None => Ok(()),
                    Some(err) => Err(err),
                };
                push_event(
                    hwnd_raw,
                    &inbox,
                    IpcEvent::ActionFinished {
                        tag: ActionTag::DisableRecommended,
                        result,
                        refreshed_status,
                    },
                );
            }
            IpcCommand::RunProbe => {
                let res = match dispatch(&mut demo, Request::RunProbe, PROBE_TIMEOUT_MS) {
                    Ok(Response::Probe(val)) => Ok(val),
                    Ok(Response::Error { message, .. }) => Err(message),
                    Ok(_) => Err("Unexpected response to RunProbe".into()),
                    Err(e) => Err(pipe_error_text(e)),
                };
                push_event(hwnd_raw, &inbox, IpcEvent::ProbeFinished(res));
            }
        }
    }
}

fn emit_status_result(
    hwnd_raw: isize,
    inbox: &Arc<Mutex<VecDeque<IpcEvent>>>,
    res: Result<Response, PipeError>,
) {
    match res {
        Ok(Response::Status(status)) => {
            push_event(hwnd_raw, inbox, IpcEvent::StatusUpdated(status));
        }
        Ok(Response::Error { message, .. }) => {
            push_event(hwnd_raw, inbox, IpcEvent::TransportError(message));
        }
        Ok(_) => {
            push_event(
                hwnd_raw,
                inbox,
                IpcEvent::TransportError("Unexpected response to GetStatus".into()),
            );
        }
        Err(PipeError::ServiceNotRunning(msg)) => {
            push_event(hwnd_raw, inbox, IpcEvent::ServiceNotRunning(msg));
        }
        Err(PipeError::SecurityRejected(msg)) => {
            push_event(hwnd_raw, inbox, IpcEvent::SecurityRejected(msg));
        }
        Err(PipeError::Timeout(msg) | PipeError::Protocol(msg) | PipeError::Os(msg)) => {
            push_event(hwnd_raw, inbox, IpcEvent::TransportError(msg));
        }
    }
}

struct ServiceHandle(SC_HANDLE);

impl Drop for ServiceHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

fn open_service(name: &str, access: u32) -> windows::core::Result<ServiceHandle> {
    let name = to_wide_null(name);
    unsafe {
        let scm = ServiceHandle(OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_CONNECT,
        )?);
        OpenServiceW(scm.0, PCWSTR(name.as_ptr()), access).map(ServiceHandle)
    }
}

fn service_state(name: &str) -> Result<SERVICE_STATUS_CURRENT_STATE, String> {
    let service = match open_service(name, SERVICE_QUERY_STATUS) {
        Ok(h) => h,
        Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() => {
            return Ok(SERVICE_STOPPED)
        }
        Err(e) => return Err(format!("{name}: {e}")),
    };
    let mut status = SERVICE_STATUS::default();
    unsafe { QueryServiceStatus(service.0, &mut status) }.map_err(|e| format!("{name}: {e}"))?;
    Ok(status.dwCurrentState)
}

fn automatic(name: &str) -> bool {
    let Ok(service) = open_service(name, SERVICE_QUERY_CONFIG) else {
        return false;
    };
    // QueryServiceConfigW documents an 8 KiB maximum including trailing strings.
    let mut buf = [0usize; 8192 / std::mem::size_of::<usize>()];
    let config = buf.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
    let mut needed = 0;
    unsafe {
        QueryServiceConfigW(service.0, Some(config), 8192, &mut needed).is_ok()
            && (*config).dwStartType == SERVICE_AUTO_START
    }
}

fn start_one(name: &str) -> Result<(), String> {
    match service_state(name)? {
        SERVICE_RUNNING => return Ok(()),
        SERVICE_START_PENDING => {}
        SERVICE_STOPPED => {
            let service = open_service(name, SERVICE_START).map_err(|e| e.to_string())?;
            if let Err(e) = unsafe { StartServiceW(service.0, None) } {
                if e.code() != ERROR_SERVICE_ALREADY_RUNNING.to_hresult() {
                    return Err(format!("{name}: {e}"));
                }
            }
        }
        _ => return Err(format!("{name}: not ready to start")),
    }
    let until = Instant::now() + PIPE_WAKE_WAIT;
    while Instant::now() < until {
        if service_state(name)? == SERVICE_RUNNING {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!("{name}: startup timed out"))
}

fn start_pair_silently() -> Result<(), String> {
    if !automatic(SERVICE_NAME) || !automatic(WATCHDOG_SERVICE_NAME) {
        return Err("Service startup configuration requires repair".into());
    }
    start_one(SERVICE_NAME)?;
    if service_state(WATCHDOG_SERVICE_NAME)? != SERVICE_RUNNING {
        if !wait_for_pipe(PIPE_WAKE_WAIT) {
            return Err("VControlSvc IPC unavailable".into());
        }
        start_one(WATCHDOG_SERVICE_NAME)?;
    }
    Ok(())
}

fn ensure_running() -> Result<Option<bool>, String> {
    let before = win_util::lifecycle()?;
    ensure_pair(before, start_pair_silently, || {
        run_elevated("ensure-running")?;
        if service_state(SERVICE_NAME)? != SERVICE_RUNNING
            || service_state(WATCHDOG_SERVICE_NAME)? != SERVICE_RUNNING
            || win_util::lifecycle()?.user_shutdown
        {
            return Err("ensure-running: services unavailable".into());
        }
        Ok(())
    })
}

fn ensure_pair(
    before: protocol::LifecycleState,
    start: impl FnOnce() -> Result<(), String>,
    repair: impl FnOnce() -> Result<(), String>,
) -> Result<Option<bool>, String> {
    if before.user_shutdown || start().is_err() {
        repair()?;
    }
    // A previous attempt may have cleared user_shutdown before startup failed.
    Ok(before.saved_autostart)
}

fn services_stopped() -> Result<bool, String> {
    Ok(service_state(SERVICE_NAME)? == SERVICE_STOPPED
        && service_state(WATCHDOG_SERVICE_NAME)? == SERVICE_STOPPED)
}

fn wait_services_stopped(
    timeout: Duration,
    mut stopped: impl FnMut() -> Result<bool, String>,
) -> Result<(), String> {
    let until = Instant::now() + timeout;
    while !stopped()? {
        if Instant::now() >= until {
            return Err(format!(
                "{SERVICE_NAME} / {WATCHDOG_SERVICE_NAME}: stop timed out"
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn request_shutdown(saved: bool) -> Result<(), String> {
    let request = protocol::Command::ShutdownAll {
        saved_autostart: Some(saved),
    };
    let response = send_pipe_request(&request, SHUTDOWN_TIMEOUT_MS);
    finish_handback(response, saved, run_elevated, services_stopped)
}

fn finish_handback(
    response: Result<Response, PipeError>,
    saved: bool,
    fallback: impl FnOnce(&str) -> Result<(), String>,
    stopped: impl FnMut() -> Result<bool, String>,
) -> Result<(), String> {
    match response {
        Ok(Response::Ok) => Ok(()),
        Ok(Response::Error { code, message }) => Err(format!("{code:?}: {message}")),
        Ok(_) => Err("Unexpected ShutdownAll response".into()),
        // Only retry if we could not open the pipe. A lost response after a
        // write may mean a handback is still in progress; never race it.
        Err(PipeError::ServiceNotRunning(reason)) => {
            // Even stopped services need Manual startup and a durable shutdown marker.
            fallback(&format!("shutdown-all --saved-autostart {saved}"))
                .map_err(|e| format!("{reason}\n{e}"))
        }
        Err(e) => Err(pipe_error_text(e)),
    }?;
    wait_services_stopped(SERVICE_STOP_WAIT, stopped)
}

/// The caller has drained local writes and stopped the polling worker.
pub fn shutdown_all(hwnd: HWND, lang: crate::i18n::Lang) -> bool {
    let saved = win_util::is_autostart_enabled();
    if let Err(detail) = request_shutdown(saved) {
        let message = crate::i18n::strings(lang).shutdown_failed;
        win_util::warning(hwnd, &format!("{message}\n\n{detail}"));
        return false;
    }
    if let Err(e) = win_util::set_start_with_windows(false, false) {
        win_util::warning(hwnd, &e);
    }
    true
}

#[cfg(windows)]
fn wait_for_pipe(timeout: Duration) -> bool {
    let pipe_wide = to_wide_null(protocol::PIPE_NAME);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if unsafe { WaitNamedPipeW(PCWSTR(pipe_wide.as_ptr()), 200) }.as_bool() {
            return true;
        }
        thread::sleep(Duration::from_millis(120));
    }
    false
}

#[cfg(windows)]
fn find_service_exe() -> Option<PathBuf> {
    if let Ok(cur) = std::env::current_exe() {
        let sibling = cur.with_file_name("vcontrol-service.exe");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let installed = PathBuf::from(pf)
            .join("V-Control")
            .join("vcontrol-service.exe");
        if installed.is_file() {
            return Some(installed);
        }
    }
    None
}

#[cfg(windows)]
fn run_elevated(args: &str) -> Result<(), String> {
    let exe = find_service_exe().ok_or("vcontrol-service.exe not found")?;
    let verb = to_wide_null("runas");
    let file = to_wide_null(&exe.to_string_lossy());
    let params = to_wide_null(args);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut sei).map_err(|e| format!("{args}: {e}"))?;
        let process = OwnedHandle(sei.hProcess);
        if process.0.is_invalid()
            || WaitForSingleObject(process.0, ELEVATED_HELPER_TIMEOUT_MS) != WAIT_OBJECT_0
        {
            return Err(format!("{args}: process completion not confirmed"));
        }
        let mut code = 0;
        GetExitCodeProcess(process.0, &mut code).map_err(|e| e.to_string())?;
        if code != 0 {
            return Err(format!("vcontrol-service.exe {args}: exit code {code}"));
        }
        Ok(())
    }
}

fn pipe_error_text(err: PipeError) -> String {
    match err {
        PipeError::ServiceNotRunning(m)
        | PipeError::SecurityRejected(m)
        | PipeError::Timeout(m)
        | PipeError::Protocol(m)
        | PipeError::Os(m) => m,
    }
}

fn dispatch(
    demo: &mut Option<DemoBackend>,
    request: Request,
    timeout_ms: u32,
) -> Result<Response, PipeError> {
    if let Some(backend) = demo.as_mut() {
        return Ok(backend.handle(request));
    }
    send_pipe_request(&request, timeout_ms)
}

#[cfg(windows)]
struct OwnedHandle(HANDLE);

#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && self.0 != HANDLE::default() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn send_pipe_request(
    request: &impl serde::Serialize,
    timeout_ms: u32,
) -> Result<Response, PipeError> {
    let mut payload =
        serde_json::to_vec(request).map_err(|e| PipeError::Protocol(e.to_string()))?;
    payload.push(b'\n');
    if payload.len() > protocol::MAX_REQUEST_BYTES {
        return Err(PipeError::Protocol(
            "Request exceeds MAX_REQUEST_BYTES".into(),
        ));
    }

    let pipe_wide = to_wide_null(protocol::PIPE_NAME);

    let wait_ok = unsafe { WaitNamedPipeW(PCWSTR(pipe_wide.as_ptr()), CONNECT_TIMEOUT_MS) };
    if !wait_ok.as_bool() {
        let err = unsafe { GetLastError() };
        if err == ERROR_FILE_NOT_FOUND || err == ERROR_PIPE_BUSY {
            return Err(PipeError::ServiceNotRunning(format!(
                "Named pipe {} unavailable (Win32 error {})",
                protocol::PIPE_NAME,
                err.0
            )));
        }
    }

    let handle = unsafe {
        CreateFileW(
            PCWSTR(pipe_wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            HANDLE::default(),
        )
    };

    let handle = match handle {
        Ok(h) if h != INVALID_HANDLE_VALUE => OwnedHandle(h),
        Ok(_) => {
            return Err(PipeError::ServiceNotRunning(
                "Invalid pipe handle returned".into(),
            ))
        }
        Err(e) => {
            let win_err = unsafe { GetLastError() };
            if win_err == ERROR_FILE_NOT_FOUND || win_err == ERROR_PIPE_BUSY {
                return Err(PipeError::ServiceNotRunning(format!(
                    "Service pipe not found ({})",
                    win_err.0
                )));
            }
            if win_err == ERROR_ACCESS_DENIED {
                return Err(PipeError::ServiceNotRunning(format!(
                    "Access denied opening pipe ({})",
                    win_err.0
                )));
            }
            return Err(PipeError::ServiceNotRunning(format!(
                "Failed to open pipe: {e}"
            )));
        }
    };

    verify_pipe_owner(handle.0)?;
    write_all_timeout(handle.0, &payload, timeout_ms)?;
    let line = read_line_timeout(handle.0, timeout_ms)?;

    serde_json::from_slice::<Response>(&line)
        .map_err(|e| PipeError::Protocol(format!("Invalid JSON response from service: {e}")))
}

#[cfg(windows)]
fn verify_pipe_owner(pipe: HANDLE) -> Result<(), PipeError> {
    let mut owner_sid = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();

    let status = unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner_sid),
            None,
            None,
            None,
            Some(&mut sd),
        )
    };

    if status.0 != 0 {
        return Err(PipeError::SecurityRejected(format!(
            "Could not query pipe owner security descriptor (error {})",
            status.0
        )));
    }

    struct SdGuard(PSECURITY_DESCRIPTOR);
    impl Drop for SdGuard {
        fn drop(&mut self) {
            if !self.0 .0.is_null() {
                unsafe {
                    let _ = LocalFree(HLOCAL(self.0 .0));
                }
            }
        }
    }
    let _guard = SdGuard(sd);

    if owner_sid.0.is_null() {
        return Err(PipeError::SecurityRejected(
            "Pipe security descriptor has no owner SID".into(),
        ));
    }

    let is_system = matches_well_known_sid(owner_sid, WinLocalSystemSid);
    let is_admin = matches_well_known_sid(owner_sid, WinBuiltinAdministratorsSid);

    if is_system || is_admin {
        Ok(())
    } else {
        Err(PipeError::SecurityRejected(
            "Pipe server is not owned by SYSTEM or Administrators — refusing connection.".into(),
        ))
    }
}

#[cfg(windows)]
fn matches_well_known_sid(
    sid: PSID,
    well_known: windows::Win32::Security::WELL_KNOWN_SID_TYPE,
) -> bool {
    let mut buf = [0u8; SECURITY_MAX_SID_SIZE as usize];
    let mut size = buf.len() as u32;
    let target_psid = PSID(buf.as_mut_ptr() as *mut std::ffi::c_void);
    unsafe {
        if CreateWellKnownSid(well_known, PSID::default(), target_psid, &mut size).is_ok() {
            EqualSid(sid, target_psid).is_ok()
        } else {
            false
        }
    }
}

#[cfg(windows)]
fn cancel_and_drain(pipe: HANDLE, operation: &OVERLAPPED) {
    // Cancellation is asynchronous. The stack OVERLAPPED and IO buffer must
    // stay alive until the kernel has finished with both.
    let mut transferred = 0;
    unsafe {
        let _ = CancelIoEx(pipe, Some(operation));
        let _ = GetOverlappedResult(pipe, operation, &mut transferred, true);
    }
}

#[cfg(windows)]
fn write_all_timeout(pipe: HANDLE, mut data: &[u8], timeout_ms: u32) -> Result<(), PipeError> {
    let event = OwnedHandle(
        unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map_err(|e| PipeError::Os(format!("CreateEventW failed: {e}")))?,
    );

    while !data.is_empty() {
        let mut overlapped = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        let mut written = 0u32;
        let res = unsafe { WriteFile(pipe, Some(data), Some(&mut written), Some(&mut overlapped)) };
        if let Err(e) = res {
            let err = unsafe { GetLastError() };
            if err != ERROR_IO_PENDING {
                return Err(PipeError::Os(format!("Pipe write failed: {e}")));
            }
            let wait = unsafe { WaitForSingleObject(event.0, timeout_ms) };
            if wait != WAIT_OBJECT_0 {
                cancel_and_drain(pipe, &overlapped);
            }
            if wait == WAIT_TIMEOUT {
                return Err(PipeError::Timeout(
                    "Timed out writing to service pipe".into(),
                ));
            }
            if wait != WAIT_OBJECT_0 {
                return Err(PipeError::Os("Wait failed during pipe write".into()));
            }
            unsafe {
                GetOverlappedResult(pipe, &overlapped, &mut written, false)
                    .map_err(|e| PipeError::Os(format!("Pipe write completion error: {e}")))?;
            }
        }
        if written == 0 {
            return Err(PipeError::Os("Pipe write transferred 0 bytes".into()));
        }
        data = &data[written as usize..];
    }
    Ok(())
}

#[cfg(windows)]
fn read_line_timeout(pipe: HANDLE, timeout_ms: u32) -> Result<Vec<u8>, PipeError> {
    let event = OwnedHandle(
        unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map_err(|e| PipeError::Os(format!("CreateEventW failed: {e}")))?,
    );

    let mut out = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];

    loop {
        let mut overlapped = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        let mut read = 0u32;
        let res = unsafe {
            ReadFile(
                pipe,
                Some(&mut chunk),
                Some(&mut read),
                Some(&mut overlapped),
            )
        };
        if let Err(e) = res {
            let err = unsafe { GetLastError() };
            if err == ERROR_BROKEN_PIPE {
                break;
            }
            if err == ERROR_IO_PENDING {
                let wait = unsafe { WaitForSingleObject(event.0, timeout_ms) };
                if wait != WAIT_OBJECT_0 {
                    cancel_and_drain(pipe, &overlapped);
                }
                if wait == WAIT_TIMEOUT {
                    return Err(PipeError::Timeout(
                        "Timed out waiting for service response".into(),
                    ));
                }
                if wait != WAIT_OBJECT_0 {
                    return Err(PipeError::Os("Wait failed during pipe read".into()));
                }
                if let Err(comp_err) =
                    unsafe { GetOverlappedResult(pipe, &overlapped, &mut read, false) }
                {
                    let last = unsafe { GetLastError() };
                    if last == ERROR_BROKEN_PIPE {
                        break;
                    }
                    if last != ERROR_MORE_DATA {
                        return Err(PipeError::Os(format!(
                            "Pipe read completion error: {comp_err}"
                        )));
                    }
                }
            } else if err != ERROR_MORE_DATA {
                return Err(PipeError::Os(format!("Pipe read failed: {e}")));
            }
        }

        if read == 0 {
            break;
        }

        let slice = &chunk[..read as usize];
        if let Some(nl) = slice.iter().position(|&b| b == b'\n') {
            out.extend_from_slice(&slice[..nl]);
            break;
        }
        if out.len() + slice.len() > MAX_RESPONSE_BYTES {
            return Err(PipeError::Protocol(
                "Service response exceeded 1 MB limit".into(),
            ));
        }
        out.extend_from_slice(slice);
    }

    if out.last() == Some(&b'\r') {
        out.pop();
    }

    if out.is_empty() {
        return Err(PipeError::Protocol("Empty response from service".into()));
    }
    Ok(out)
}

#[cfg(not(windows))]
fn send_pipe_request(
    _request: &impl serde::Serialize,
    _timeout_ms: u32,
) -> Result<Response, PipeError> {
    Err(PipeError::ServiceNotRunning(
        "Named pipes are only supported on Windows".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_retry_keeps_autostart_and_repairs_a_disabled_watchdog() {
        let mut before = protocol::LifecycleState {
            user_shutdown: true,
            saved_autostart: Some(true),
            ..Default::default()
        };
        assert!(ensure_pair(before, || panic!(), || Err("startup failed".into())).is_err());
        before.user_shutdown = false;
        let mut repaired = false;
        let saved = ensure_pair(
            before,
            || Err("VControlWatchdog disabled".into()),
            || {
                repaired = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(repaired);
        assert_eq!(saved, Some(true));
        assert_eq!(ensure_pair(before, || Ok(()), || panic!()), Ok(Some(true)));
    }

    #[test]
    fn refused_or_uncertain_handback_never_invokes_scm_fallback() {
        for response in [
            Ok(Response::Error {
                code: ErrorCode::VerificationFailed,
                message: "BIOS Auto rejected".into(),
            }),
            Err(PipeError::Timeout("pending".into())),
            Err(PipeError::SecurityRejected("untrusted".into())),
            Err(PipeError::Protocol("invalid".into())),
        ] {
            let detail = finish_handback(response, true, |_| panic!("fallback"), || panic!("SCM"))
                .unwrap_err();
            assert!(!detail.is_empty());
        }
        assert!(finish_handback(Ok(Response::Ok), false, |_| panic!(), || Ok(true)).is_ok());
    }

    #[test]
    fn unreachable_pipe_requires_shutdown_all_even_when_services_already_stopped() {
        let offline = || Err(PipeError::ServiceNotRunning("offline".into()));
        for saved in [false, true] {
            let mut invoked = false;
            finish_handback(
                offline(),
                saved,
                |args| {
                    assert_eq!(args, format!("shutdown-all --saved-autostart {saved}"));
                    invoked = true;
                    Ok(())
                },
                || Ok(true),
            )
            .unwrap();
            assert!(invoked);
        }
        let err = finish_handback(offline(), false, |_| Err("exit code 1".into()), || panic!())
            .unwrap_err();
        assert!(err.contains("exit code 1"));
    }

    #[test]
    fn stop_wait_requires_scm_confirmation() {
        assert!(wait_services_stopped(Duration::ZERO, || Ok(true)).is_ok());
        assert!(wait_services_stopped(Duration::ZERO, || Ok(false)).is_err());
        assert!(wait_services_stopped(Duration::ZERO, || Err("SCM".into())).is_err());
    }
}
