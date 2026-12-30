//! Service installation & uninstallation for `VControlSvc` and `VControlWatchdog`.
//!
//! Security requirement: service binaries MUST be installed under `%ProgramFiles%\V-Control`
//! (non-user-writable) and `%ProgramData%\V-Control` must have an admin-only ACL.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vcontrol_core::protocol;
use windows::core::PCWSTR;
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use crate::heartbeat::program_data_file;
use crate::security::{
    apply_service_start_dacl, ensure_admin_dir, lock_admin_dir, to_wide_null,
    validate_program_files_dir,
};

pub const SERVICE_NAME: &str = "VControlSvc";
pub const SERVICE_DISPLAY_NAME: &str = "V-Control Hardware & HP Service Manager";
pub const WATCHDOG_SERVICE_NAME: &str = "VControlWatchdog";
pub const WATCHDOG_DISPLAY_NAME: &str = "V-Control Thermal Safety Watchdog";

const PIPE_READY_TIMEOUT: Duration = Duration::from_secs(6);

pub fn default_install_dir() -> PathBuf {
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    pf.join("V-Control")
}

/// Installs both `VControlSvc` and `VControlWatchdog` under `%ProgramFiles%\V-Control`
/// (LocalSystem, Automatic start, independent processes) and waits until the IPC pipe is ready.
pub fn install_services() -> Result<(), String> {
    let install_dir = default_install_dir();
    validate_program_files_dir(&install_dir)?;

    let data_dir = program_data_file("V-Control");
    ensure_admin_dir(&data_dir)?;
    // The folder may predate the install and be owned by an unprivileged user.
    lock_admin_dir(&data_dir)?;

    std::fs::create_dir_all(&install_dir)
        .map_err(|e| format!("failed to create {}: {e}", install_dir.display()))?;

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("failed to locate current executable: {e}"))?;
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
    if !same_path(&current_exe, &dst_service) || !same_path(&src_watchdog, &dst_watchdog) {
        stop_if_running(&manager, WATCHDOG_SERVICE_NAME);
        stop_if_running(&manager, SERVICE_NAME);
    }

    copy_if_different(&current_exe, &dst_service)?;
    copy_if_different(&src_watchdog, &dst_watchdog)?;

    register_or_update_service(
        &manager,
        SERVICE_NAME,
        SERVICE_DISPLAY_NAME,
        "V-Control driverless HP service manager and WMI/NVML telemetry backend.",
        &dst_service,
    )?;

    register_or_update_service(
        &manager,
        WATCHDOG_SERVICE_NAME,
        WATCHDOG_DISPLAY_NAME,
        "Independent thermal safety watchdog that hands fan control back to BIOS Auto if VControlSvc stalls.",
        &dst_watchdog,
    )?;

    // Allow Interactive Users to query & start (only!) so vcontrol-ui can auto-start
    // a stopped service silently without UAC. Stop/delete/config stay Admin/SYSTEM only.
    let _ = apply_service_start_dacl(SERVICE_NAME);
    let _ = apply_service_start_dacl(WATCHDOG_SERVICE_NAME);

    start_service_and_wait(&manager, SERVICE_NAME)?;
    start_service_and_wait(&manager, WATCHDOG_SERVICE_NAME)?;
    let _ = wait_for_ipc_pipe(PIPE_READY_TIMEOUT);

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

    let svc_registered = manager
        .open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS)
        .is_ok();
    let wd_registered = manager
        .open_service(WATCHDOG_SERVICE_NAME, ServiceAccess::QUERY_STATUS)
        .is_ok();

    if !svc_registered || !wd_registered || !dst_service.is_file() || !dst_watchdog.is_file() {
        return install_services();
    }

    let _ = apply_service_start_dacl(SERVICE_NAME);
    let _ = apply_service_start_dacl(WATCHDOG_SERVICE_NAME);

    start_service_and_wait(&manager, SERVICE_NAME)?;
    start_service_and_wait(&manager, WATCHDOG_SERVICE_NAME)?;
    let _ = wait_for_ipc_pipe(PIPE_READY_TIMEOUT);

    println!("Services {SERVICE_NAME} and {WATCHDOG_SERVICE_NAME} are running");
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

fn stop_if_running(manager: &ServiceManager, name: &str) {
    let Ok(svc) = manager.open_service(name, ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)
    else {
        return;
    };
    if let Ok(status) = svc.query_status() {
        if status.current_state != ServiceState::Stopped {
            let _ = svc.stop();
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(200));
                if svc
                    .query_status()
                    .is_ok_and(|s| s.current_state == ServiceState::Stopped)
                {
                    break;
                }
            }
        }
    }
}

fn start_service_and_wait(manager: &ServiceManager, name: &str) -> Result<(), String> {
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
            if let Err(e) = service.start::<&str>(&[]) {
                // Race-safe: treat already-running as success.
                let already_running = service
                    .query_status()
                    .is_ok_and(|s| {
                        matches!(s.current_state, ServiceState::Running | ServiceState::StartPending)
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

    Ok(())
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
) -> Result<(), String> {
    let info = ServiceInfo {
        name: OsString::from(name),
        display_name: OsString::from(display_name),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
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
    let _ = service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(3600)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![
            ServiceAction {
                action_type: ServiceActionType::Restart,
                delay: Duration::from_secs(5),
            },
            ServiceAction {
                action_type: ServiceActionType::Restart,
                delay: Duration::from_secs(15),
            },
            ServiceAction {
                action_type: ServiceActionType::None,
                delay: Duration::ZERO,
            },
        ]),
    });

    Ok(())
}
