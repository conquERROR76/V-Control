//! Independent V-Control Thermal Safety Watchdog (`VControlWatchdog`).
//!
//! Monitors `%ProgramData%\V-Control\heartbeat`. If `VControlSvc` stops updating
//! its heartbeat while a non-Auto thermal mode is active on a write-verified board,
//! the watchdog performs the safe 3-step `Max -> Auto` BIOS handback.
//! On read-only boards (such as 8BD4 while unverified), it performs no hardware writes.

mod monitor;
mod wmi;

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::{
    SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT,
};
use windows_service::define_windows_service;
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_dispatcher;

use crate::monitor::{
    FileHeartbeatSource, HeartbeatSource, PollOutcome, SystemClock, WatchdogEngine,
};
use crate::wmi::WatchdogWmi;

const WATCHDOG_SERVICE_NAME: &str = "VControlWatchdog";
const POLL_INTERVAL: Duration = Duration::from_secs(2);

static CONSOLE_SHUTDOWN: OnceLock<Arc<AtomicBool>> = OnceLock::new();

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> BOOL {
    if matches!(
        ctrl_type,
        CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT
    ) {
        if let Some(flag) = CONSOLE_SHUTDOWN.get() {
            flag.store(true, Ordering::Release);
            return BOOL(1);
        }
    }
    BOOL(0)
}

define_windows_service!(ffi_watchdog_main, watchdog_service_main);

fn watchdog_service_main(args: Vec<OsString>) {
    if let Err(err) = run_scm_watchdog(args.iter().any(|arg| arg == "--ensure-running")) {
        eprintln!("VControlWatchdog fatal error: {err}");
    }
}

fn run_scm_watchdog(resuming: bool) -> Result<(), String> {
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_cb = shutdown.clone();

    let status_handle =
        service_control_handler::register(WATCHDOG_SERVICE_NAME, move |ev| match ev {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop | ServiceControl::Shutdown | ServiceControl::Preshutdown => {
                shutdown_cb.store(true, Ordering::Release);
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        })
        .map_err(|e| format!("service_control_handler::register failed: {e}"))?;

    status_handle
        .set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP
                | ServiceControlAccept::SHUTDOWN
                | ServiceControlAccept::PRESHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })
        .map_err(|e| format!("set_service_status(Running) failed: {e}"))?;

    if resuming {
        // ensure-running can commit only after SCM observes both hosts running.
        // A failed or interrupted start must not leave the watchdog alive.
        let source = FileHeartbeatSource::default_path();
        let deadline = Instant::now() + Duration::from_secs(15);
        while source.user_shutdown()
            && Instant::now() < deadline
            && !shutdown.load(Ordering::Acquire)
        {
            thread::sleep(Duration::from_millis(100));
        }
    }
    if !shutdown.load(Ordering::Acquire) && !FileHeartbeatSource::default_path().user_shutdown() {
        run_watchdog_loop(shutdown);
    }

    let _ = status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    });
    Ok(())
}

fn run_watchdog_loop(shutdown: Arc<AtomicBool>) {
    let wmi = WatchdogWmi::spawn();
    let (board_id, bios_version) = wmi.read_board_and_bios().unwrap_or_default();
    let mut engine = WatchdogEngine::new(
        FileHeartbeatSource::default_path(),
        wmi.clone(),
        SystemClock,
        board_id,
        bios_version,
    );

    while !shutdown.load(Ordering::Acquire) {
        if engine.poll_once() == PollOutcome::UserShutdown {
            break;
        }
        let mut remaining = POLL_INTERVAL;
        while remaining > Duration::ZERO && !shutdown.load(Ordering::Acquire) {
            let step = remaining.min(Duration::from_millis(200));
            thread::sleep(step);
            remaining = remaining.saturating_sub(step);
        }
    }

    wmi.shutdown();
}

fn run_console() {
    let shutdown = Arc::new(AtomicBool::new(false));
    let _ = CONSOLE_SHUTDOWN.set(shutdown.clone());
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }
    eprintln!("vcontrol-watchdog running in console mode. Press Ctrl-C to stop.");
    run_watchdog_loop(shutdown);
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("run-console") => run_console(),
        Some("--help") | Some("-h") => {
            eprintln!(
                "V-Control Watchdog ({})\n\
                 Usage:\n\
                   vcontrol-watchdog run-console  Run in foreground for development\n\
                   vcontrol-watchdog              Run as Windows Service (VControlWatchdog)",
                env!("CARGO_PKG_VERSION")
            );
        }
        Some(other) => {
            eprintln!("Unknown argument: {other}");
            std::process::exit(2);
        }
        None => {
            if let Err(e) = service_dispatcher::start(WATCHDOG_SERVICE_NAME, ffi_watchdog_main) {
                eprintln!("Failed to connect to Windows Service Control Manager: {e}");
                std::process::exit(1);
            }
        }
    }
}
