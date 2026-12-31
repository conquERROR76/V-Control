//! Service installation & uninstallation for `VControlSvc` and `VControlWatchdog`.
//!
//! Security requirement: service binaries MUST be installed under `%ProgramFiles%\V-Control`
//! (non-user-writable) and `%ProgramData%\V-Control` must have an admin-only ACL.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vcontrol_core::protocol::{self, LifecycleState};
use windows::core::PCWSTR;
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use crate::heartbeat::{
    lifecycle_path, now_unix_ms, program_data_file, read_lifecycle, write_lifecycle,
};
use crate::security::{
    apply_service_start_dacl, ensure_admin_dir, lock_admin_dir, to_wide_null,
    validate_program_files_dir,
};

use crate::services::{configure_start_type, StartType};

pub const SERVICE_NAME: &str = "VControlSvc";
pub const SERVICE_DISPLAY_NAME: &str = "V-Control Hardware & HP Service Manager";
pub const WATCHDOG_SERVICE_NAME: &str = "VControlWatchdog";
pub const WATCHDOG_DISPLAY_NAME: &str = "V-Control Thermal Safety Watchdog";

const PIPE_READY_TIMEOUT: Duration = Duration::from_secs(6);
pub const ENSURE_ARG: &str = "--ensure-running";

pub fn default_install_dir() -> PathBuf {
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    pf.join("V-Control")
}

/// Installs both `VControlSvc` and `VControlWatchdog` under `%ProgramFiles%\V-Control`
/// (LocalSystem, independent processes). Preserve an intentional shutdown
/// across upgrades, otherwise wait for the service pipe before starting the watchdog.
pub fn install_services() -> Result<(), String> {
    let install_dir = default_install_dir();
    validate_program_files_dir(&install_dir)?;

    let data_dir = program_data_file("V-Control");
    ensure_admin_dir(&data_dir)?;
    // The folder may predate the install and be owned by an unprivileged user.
    lock_admin_dir(&data_dir)?;
    let paused = read_lifecycle(&lifecycle_path())?.user_shutdown;
    let start_type = if paused {
        ServiceStartType::OnDemand
    } else {
        ServiceStartType::AutoStart
    };

    std::fs::create_dir_all(&install_dir)
        .map_err(|e| format!("failed to create {}: {e}", install_dir.display()))?;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("failed to locate current executable: {e}"))?;
    let current_dir = current_exe
        .parent()
        .ok_or_else(|| "executable has no parent directory".to_string())?;
    let src_watchdog = current_dir.join("vcontrol-watchdog.exe");
    if !src_watchdog.is_file() {
        return Err(format!(
            "sibling watchdog binary not found at {}; build both vcontrol-service and vcontrol-watchdog first",
            src_watchdog.display()
        ));
    }

    let dst_service = install_dir.join("vcontrol-service.exe");
    let dst_watchdog = install_dir.join("vcontrol-watchdog.exe");

    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|e| format!("failed to open SCM (run as Administrator): {e}"))?;

    // Stop any running instances before replacing binaries under Program Files.
    if paused || !same_path(&current_exe, &dst_service) || !same_path(&src_watchdog, &dst_watchdog)
    {
        stop_and_wait(&manager, WATCHDOG_SERVICE_NAME, StopPolicy::AllowMissing)?;
        stop_and_wait(&manager, SERVICE_NAME, StopPolicy::AllowMissing)?;
    }

    copy_if_different(&current_exe, &dst_service)?;
    copy_if_different(&src_watchdog, &dst_watchdog)?;

    register_or_update_service(
        &manager,
        SERVICE_NAME,
        SERVICE_DISPLAY_NAME,
        "V-Control driverless HP service manager and WMI/NVML telemetry backend.",
        &dst_service,
        start_type,
    )?;

    register_or_update_service(
        &manager,
        WATCHDOG_SERVICE_NAME,
        WATCHDOG_DISPLAY_NAME,
        "Independent thermal safety watchdog that hands fan control back to BIOS Auto if VControlSvc stalls.",
        &dst_watchdog,
        start_type,
    )?;

    if !paused {
        start_pair(&manager, false)?;
    }

    println!(
        "Installed {SERVICE_NAME} and {WATCHDOG_SERVICE_NAME} under {}",
        install_dir.display()
    );
    Ok(())
}

/// Ensures `VControlSvc` and `VControlWatchdog` are installed, configured with interactive
/// start permission, running, and accepting IPC connections.
pub fn ensure_services_running() -> Result<(), String> {
    let install_dir = default_install_dir();
    let dst_service = install_dir.join("vcontrol-service.exe");
    let dst_watchdog = install_dir.join("vcontrol-watchdog.exe");

    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|e| format!("failed to open SCM (run as Administrator): {e}"))?;

    let data_dir = program_data_file("V-Control");
    ensure_admin_dir(&data_dir)?;
    lock_admin_dir(&data_dir)?;
    let path = lifecycle_path();
    let state = read_lifecycle(&path)?;
    if !dst_service.is_file()
        || !dst_watchdog.is_file()
        || [SERVICE_NAME, WATCHDOG_SERVICE_NAME].iter().any(|name| {
            manager
                .open_service(*name, ServiceAccess::QUERY_STATUS)
                .is_err()
        })
    {
        install_services()?;
    }
    let result = (|| {
        for name in [SERVICE_NAME, WATCHDOG_SERVICE_NAME] {
            set_automatic(&manager, name, true)?;
            apply_service_start_dacl(name)?;
        }
        // While paused the two SCM hosts wait for this commit before applying
        // profiles / monitoring. Keep saved_autostart for a subsequent UI retry.
        resume_pair(
            state,
            |paused| start_pair(&manager, paused),
            |updated| write_lifecycle(&path, updated),
        )
    })();
    if let Err(err) = result {
        if state.user_shutdown {
            for name in [WATCHDOG_SERVICE_NAME, SERVICE_NAME] {
                if let Err(e) = set_automatic(&manager, name, false)
                    .and_then(|_| stop_and_wait(&manager, name, StopPolicy::Clean))
                {
                    eprintln!("failed to restore paused {name}: {e}");
                }
            }
        }
        return Err(err);
    }

    println!("Services {SERVICE_NAME} and {WATCHDOG_SERVICE_NAME} are running");
    Ok(())
}

fn resume_pair(
    mut state: LifecycleState,
    start: impl FnOnce(bool) -> Result<(), String>,
    persist: impl FnOnce(&LifecycleState) -> Result<(), String>,
) -> Result<(), String> {
    start(state.user_shutdown)?;
    if state.user_shutdown {
        state.user_shutdown = false;
        state.updated_unix_secs = now_unix_ms() / 1000;
        persist(&state)?;
    }
    Ok(())
}

/// Stops (if running) and deletes `VControlWatchdog` and `VControlSvc` from SCM.
pub fn uninstall_services() -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|e| format!("failed to open SCM (run as Administrator): {e}"))?;

    for name in [WATCHDOG_SERVICE_NAME, SERVICE_NAME] {
        match manager.open_service(
            name,
            ServiceAccess::STOP | ServiceAccess::QUERY_STATUS | ServiceAccess::DELETE,
        ) {
            Ok(svc) => {
                if let Ok(status) = svc.query_status() {
                    if status.current_state != ServiceState::Stopped {
                        let _ = svc.stop();
                        for _ in 0..30 {
                            std::thread::sleep(Duration::from_millis(250));
                            if svc
                                .query_status()
                                .is_ok_and(|s| s.current_state == ServiceState::Stopped)
                            {
                                break;
                            }
                        }
                    }
                }
                svc.delete()
                    .map_err(|e| format!("failed to delete service {name}: {e}"))?;
                println!("Uninstalled service {name}");
            }
            Err(_) => {
                println!("Service {name} is not installed (skipping)");
            }
        }
    }

    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn start_pair(manager: &ServiceManager, resuming: bool) -> Result<(), String> {
    start_service_and_wait(manager, SERVICE_NAME, resuming)?;
    if !wait_for_ipc_pipe(PIPE_READY_TIMEOUT) {
        return Err(format!("{SERVICE_NAME} IPC readiness timed out"));
    }
    start_service_and_wait(manager, WATCHDOG_SERVICE_NAME, resuming)?;
    for name in [SERVICE_NAME, WATCHDOG_SERVICE_NAME] {
        let status = manager
            .open_service(name, ServiceAccess::QUERY_STATUS)
            .and_then(|svc| svc.query_status())
            .map_err(|e| format!("status {name}: {e}"))?;
        if status.current_state != ServiceState::Running {
            return Err(format!("{name} exited during startup"));
        }
    }
    Ok(())
}

fn scm() -> Result<ServiceManager, String> {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .map_err(|e| format!("SCM: {e}"))
}

pub fn watchdog_state() -> Result<ServiceState, String> {
    match scm()?
        .open_service(WATCHDOG_SERVICE_NAME, ServiceAccess::QUERY_STATUS)
        .and_then(|svc| svc.query_status())
    {
        Ok(status) => Ok(status.current_state),
        Err(windows_service::Error::Winapi(e)) if e.raw_os_error() == Some(1060) => {
            Ok(ServiceState::Stopped)
        }
        Err(e) => Err(format!("watchdog status: {e}")),
    }
}

fn set_automatic(manager: &ServiceManager, name: &str, automatic: bool) -> Result<(), String> {
    let svc = manager
        .open_service(name, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START)
        .map_err(|e| format!("open {name}: {e}"))?;
    configure_start_type(
        name,
        if automatic {
            StartType::Auto
        } else {
            StartType::Manual
        },
    )?;
    configure_recovery(&svc, name, automatic)
}

pub fn manual_shutdown(
    stop_main: bool,
    commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let manager = scm()?;
    let paused = read_lifecycle(&lifecycle_path())?.user_shutdown;
    shutdown_transaction(
        stop_main,
        paused,
        |name, step| match step {
            ShutdownStep::Manual => set_automatic(&manager, name, false),
            ShutdownStep::Stop if name == SERVICE_NAME => {
                stop_and_wait(&manager, name, StopPolicy::OfflineRecovery)
            }
            ShutdownStep::Stop => stop_and_wait(&manager, name, StopPolicy::Clean),
            ShutdownStep::Automatic => set_automatic(&manager, name, true),
            ShutdownStep::Start => start_service_and_wait(&manager, name, false),
        },
        commit,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShutdownStep {
    Manual,
    Stop,
    Automatic,
    Start,
}

fn shutdown_transaction(
    stop_main: bool,
    paused: bool,
    mut scm_step: impl FnMut(&'static str, ShutdownStep) -> Result<(), String>,
    commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    use ShutdownStep::*;
    let result = (|| {
        scm_step(WATCHDOG_SERVICE_NAME, Manual)?;
        scm_step(WATCHDOG_SERVICE_NAME, Stop)?;
        scm_step(SERVICE_NAME, Manual)?;
        if stop_main {
            scm_step(SERVICE_NAME, Stop)?;
        }
        commit()
    })();
    let Err(err) = result else {
        return Ok(());
    };
    if !paused {
        // Commit lifecycle last, so a restarted watchdog sees user_shutdown=false.
        // Attempt watchdog repair even if the main service ACL blocks rollback.
        let mut failures = Vec::new();
        for name in [WATCHDOG_SERVICE_NAME, SERVICE_NAME] {
            if let Err(e) = scm_step(name, Automatic) {
                failures.push(e);
            }
            if name == WATCHDOG_SERVICE_NAME || stop_main {
                if let Err(e) = scm_step(name, Start) {
                    failures.push(e);
                }
            }
        }
        if !failures.is_empty() {
            return Err(format!("{err}; SCM rollback: {}", failures.join(", ")));
        }
    }
    Err(err)
}

#[derive(PartialEq, Eq)]
enum StopPolicy {
    Clean,
    AllowMissing,
    // A failed handback may be why the service exited nonzero. Once STOPPED
    // is confirmed, the elevated fallback can retry and verify independently.
    OfflineRecovery,
}

fn stop_and_wait(manager: &ServiceManager, name: &str, policy: StopPolicy) -> Result<(), String> {
    let svc = match manager.open_service(name, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS) {
        Ok(svc) => svc,
        Err(windows_service::Error::Winapi(e))
            if policy == StopPolicy::AllowMissing && e.raw_os_error() == Some(1060) =>
        {
            return Ok(())
        }
        Err(e) => return Err(format!("open {name}: {e}")),
    };
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut sent = false;
    loop {
        let status = svc
            .query_status()
            .map_err(|e| format!("{name} status: {e}"))?;
        match status.current_state {
            ServiceState::Stopped => {
                if sent
                    && policy != StopPolicy::OfflineRecovery
                    && status.exit_code != windows_service::service::ServiceExitCode::Win32(0)
                {
                    return Err(format!("{name} stopped with {:?}", status.exit_code));
                }
                return Ok(());
            }
            ServiceState::StartPending | ServiceState::StopPending => {}
            _ if !sent => {
                svc.stop().map_err(|e| format!("stop {name}: {e}"))?;
                sent = true;
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err(format!("{name} did not stop within 6 seconds"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn start_service_and_wait(
    manager: &ServiceManager,
    name: &str,
    resuming: bool,
) -> Result<(), String> {
    let service = manager
        .open_service(name, ServiceAccess::START | ServiceAccess::QUERY_STATUS)
        .map_err(|e| format!("open_service({name}) failed: {e}"))?;

    let state = service
        .query_status()
        .map(|s| s.current_state)
        .unwrap_or(ServiceState::Stopped);

    match state {
        ServiceState::Running => return Ok(()),
        ServiceState::StartPending => {}
        _ => {
            let args: &[&str] = if resuming { &[ENSURE_ARG] } else { &[] };
            if let Err(e) = service.start(args) {
                // Race-safe: treat already-running as success.
                let already_running = service.query_status().is_ok_and(|s| {
                    matches!(
                        s.current_state,
                        ServiceState::Running | ServiceState::StartPending
                    )
                });
                if !already_running {
                    return Err(format!("start({name}) failed: {e}"));
                }
            }
        }
    }

    let deadline = Instant::now() + PIPE_READY_TIMEOUT;
    while Instant::now() < deadline {
        if service
            .query_status()
            .is_ok_and(|s| s.current_state == ServiceState::Running)
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    Err(format!("{name} did not reach RUNNING within 6 seconds"))
}

fn wait_for_ipc_pipe(timeout: Duration) -> bool {
    let pipe_wide = to_wide_null(protocol::PIPE_NAME);
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        // SAFETY: `pipe_wide` is NUL-terminated.
        if unsafe { WaitNamedPipeW(PCWSTR(pipe_wide.as_ptr()), 100) }.as_bool() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn copy_if_different(src: &Path, dst: &Path) -> Result<(), String> {
    if same_path(src, dst) {
        return Ok(());
    }
    let mut last_err = None;
    for attempt in 0..8 {
        match std::fs::copy(src, dst) {
            Ok(_) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 7 {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
    Err(format!(
        "failed to copy {} -> {}: {}",
        src.display(),
        dst.display(),
        last_err.map(|e| e.to_string()).unwrap_or_default()
    ))
}

fn register_or_update_service(
    manager: &ServiceManager,
    name: &str,
    display_name: &str,
    description: &str,
    exe_path: &Path,
    start_type: ServiceStartType,
) -> Result<(), String> {
    let info = ServiceInfo {
        name: OsString::from(name),
        display_name: OsString::from(display_name),
        service_type: ServiceType::OWN_PROCESS,
        start_type,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe_path.to_path_buf(),
        launch_arguments: vec![],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };

    let service = match manager.open_service(
        name,
        ServiceAccess::CHANGE_CONFIG | ServiceAccess::START | ServiceAccess::QUERY_STATUS,
    ) {
        Ok(existing) => {
            existing
                .change_config(&info)
                .map_err(|e| format!("change_config({name}) failed: {e}"))?;
            existing
        }
        Err(_) => manager
            .create_service(
                &info,
                ServiceAccess::CHANGE_CONFIG | ServiceAccess::START | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|e| format!("create_service({name}) failed: {e}"))?,
    };

    let _ = service.set_description(description);
    configure_recovery(&service, name, start_type == ServiceStartType::AutoStart)?;
    apply_service_start_dacl(name)
}

fn configure_recovery(
    service: &windows_service::service::Service,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(3600)),
            reboot_msg: None,
            command: None,
            // Some(empty) supplies a non-null pointer with cActions=0. None
            // leaves the previous SCM restart schedule intact.
            actions: Some(if enabled {
                vec![
                    ServiceAction {
                        action_type: ServiceActionType::Restart,
                        delay: Duration::from_secs(15),
                    },
                    ServiceAction {
                        action_type: ServiceActionType::Restart,
                        delay: Duration::from_secs(30),
                    },
                    ServiceAction {
                        action_type: ServiceActionType::None,
                        delay: Duration::ZERO,
                    },
                ]
            } else {
                Vec::new()
            }),
        })
        .map_err(|e| format!("failure recovery for {name}: {e}"))?;
    service
        .set_failure_actions_on_non_crash_failures(enabled)
        .map_err(|e| format!("failure recovery flag for {name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ShutdownStep::*;

    #[test]
    fn failed_service_config_restores_and_restarts_watchdog() {
        let mut steps = Vec::new();
        let result = shutdown_transaction(
            false,
            false,
            |name, step| {
                steps.push((name, step));
                if name == SERVICE_NAME && step == Manual {
                    return Err("config failed".into());
                }
                Ok(())
            },
            || panic!("must not mark shutdown complete"),
        );
        assert_eq!(result.unwrap_err(), "config failed");
        assert_eq!(
            steps,
            [
                (WATCHDOG_SERVICE_NAME, Manual),
                (WATCHDOG_SERVICE_NAME, Stop),
                (SERVICE_NAME, Manual),
                (WATCHDOG_SERVICE_NAME, Automatic),
                (WATCHDOG_SERVICE_NAME, Start),
                (SERVICE_NAME, Automatic),
            ]
        );
    }

    #[test]
    fn offline_handback_requires_both_stops_and_propagates_failure() {
        let stopped = std::cell::RefCell::new(Vec::new());
        let result = shutdown_transaction(
            true,
            false,
            |name, step| {
                if step == Stop {
                    stopped.borrow_mut().push(name);
                }
                Ok(())
            },
            || {
                assert_eq!(*stopped.borrow(), [WATCHDOG_SERVICE_NAME, SERVICE_NAME]);
                Err("verification failed".into())
            },
        );
        assert_eq!(result.unwrap_err(), "verification failed");
        let result = shutdown_transaction(
            true,
            false,
            |name, step| {
                if name == SERVICE_NAME && step == Stop {
                    return Err("still running".into());
                }
                Ok(())
            },
            || panic!("must not create competing WMI worker"),
        );
        assert_eq!(result.unwrap_err(), "still running");
    }

    #[test]
    fn resume_commits_only_after_success_and_preserves_saved_autostart() {
        for saved_autostart in [Some(true), Some(false), None] {
            let state = LifecycleState {
                user_shutdown: true,
                saved_autostart,
                updated_unix_secs: 0,
            };
            assert!(resume_pair(
                state,
                |_| Err("watchdog failed".into()),
                |_| panic!("early commit")
            )
            .is_err());
            let mut published = None;
            resume_pair(
                state,
                |paused| {
                    assert!(paused);
                    Ok(())
                },
                |updated| {
                    published = Some(*updated);
                    Ok(())
                },
            )
            .unwrap();
            let updated = published.unwrap();
            assert!(!updated.user_shutdown);
            assert_eq!(updated.saved_autostart, saved_autostart);
        }
    }
}
