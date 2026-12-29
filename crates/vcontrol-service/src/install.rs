//! Service installation & uninstallation for `VControlSvc` and `VControlWatchdog`.
//!
//! Security requirement: service binaries MUST be installed under `%ProgramFiles%\V-Control`
//! (non-user-writable) and `%ProgramData%\V-Control` must have an admin-only ACL.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl, ServiceFailureActions,
    ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState, ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use crate::heartbeat::program_data_file;
use crate::security::{ensure_admin_dir, lock_admin_dir, validate_program_files_dir};

pub const SERVICE_NAME: &str = "VControlSvc";
pub const SERVICE_DISPLAY_NAME: &str = "V-Control Hardware & HP Service Manager";
pub const WATCHDOG_SERVICE_NAME: &str = "VControlWatchdog";
pub const WATCHDOG_DISPLAY_NAME: &str = "V-Control Thermal Safety Watchdog";

pub fn default_install_dir() -> PathBuf {
    let pf = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    pf.join("V-Control")
}

/// Installs both `VControlSvc` and `VControlWatchdog` under `%ProgramFiles%\V-Control`
/// (LocalSystem, Automatic start, independent processes).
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

    copy_if_different(&current_exe, &dst_service)?;
    copy_if_different(&src_watchdog, &dst_watchdog)?;

    let manager = ServiceManager::local_computer(
        None::<&str>,
        ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
    )
    .map_err(|e| format!("failed to open SCM (run as Administrator): {e}"))?;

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

    for name in [SERVICE_NAME, WATCHDOG_SERVICE_NAME] {
        let service = manager
            .open_service(name, ServiceAccess::START | ServiceAccess::QUERY_STATUS)
            .map_err(|e| format!("open_service({name}) failed: {e}"))?;
        let running = service
            .query_status()
            .is_ok_and(|s| s.current_state == ServiceState::Running);
        if !running {
            service
                .start::<&str>(&[])
                .map_err(|e| format!("start({name}) failed: {e}"))?;
        }
    }

    println!(
        "Installed {SERVICE_NAME} and {WATCHDOG_SERVICE_NAME} under {}",
        install_dir.display()
    );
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

fn copy_if_different(src: &Path, dst: &Path) -> Result<(), String> {
    let same = match (std::fs::canonicalize(src), std::fs::canonicalize(dst)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same {
        std::fs::copy(src, dst)
            .map_err(|e| format!("failed to copy {} -> {}: {e}", src.display(), dst.display()))?;
    }
    Ok(())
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
