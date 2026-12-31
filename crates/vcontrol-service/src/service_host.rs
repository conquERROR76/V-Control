//! Windows Service Control Manager (SCM) lifecycle host for `VControlSvc`.
//! Handles Stop, Shutdown, Preshutdown, and PowerEvent (Sleep / Resume).

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use windows_service::define_windows_service;
use windows_service::service::{
    PowerEventParam, ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState,
    ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_dispatcher;

use crate::install::SERVICE_NAME;
use crate::ipc::ShutdownSignal;
use crate::{run_service_runtime, ServiceRuntime};

define_windows_service!(ffi_service_main, vcontrol_service_main);

pub fn start_windows_service() -> windows_service::Result<()> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)
}

fn vcontrol_service_main(arguments: Vec<OsString>) {
    if let Err(err) = run_scm_service(
        arguments
            .iter()
            .any(|arg| arg == crate::install::ENSURE_ARG),
    ) {
        eprintln!("VControlSvc fatal error: {err}");
    }
}

fn run_scm_service(resuming: bool) -> Result<(), String> {
    let shutdown = Arc::new(ShutdownSignal::new()?);
    let runtime = Arc::new(ServiceRuntime::new());

    let shutdown_cb = shutdown.clone();
    let runtime_cb = runtime.clone();

    let status_handle = service_control_handler::register(SERVICE_NAME, move |control_event| {
        match control_event {
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            ServiceControl::Stop | ServiceControl::Shutdown | ServiceControl::Preshutdown => {
                // The runtime drains IPC and verifies handback before stopping WMI.
                shutdown_cb.trigger();
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::PowerEvent(param) => {
                match param {
                    PowerEventParam::Suspend => {
                        if let Err(err) = runtime_cb.suspend() {
                            eprintln!("suspend handback: {err}");
                        }
                    }
                    PowerEventParam::ResumeAutomatic | PowerEventParam::ResumeSuspend => {
                        // Spawn off SCM callback thread so profile reapply never blocks SCM.
                        let rt = runtime_cb.clone();
                        let _ = std::thread::Builder::new()
                            .name("vcontrol-resume".into())
                            .spawn(move || rt.on_resume());
                    }
                    _ => {}
                }
                ServiceControlHandlerResult::NoError
            }
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    })
    .map_err(|e| format!("service_control_handler::register failed: {e}"))?;

    status_handle
        .set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP
                | ServiceControlAccept::SHUTDOWN
                | ServiceControlAccept::PRESHUTDOWN
                | ServiceControlAccept::POWER_EVENT,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })
        .map_err(|e| format!("set_service_status(Running) failed: {e}"))?;

    let run_result = run_service_runtime(runtime, shutdown, resuming);

    let exit_code = if run_result.is_ok() { 0 } else { 1 };
    let _ = status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(exit_code),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    });

    run_result
}
