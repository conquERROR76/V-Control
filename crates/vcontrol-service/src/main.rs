//! V-Control privileged Windows service (`VControlSvc`) & CLI.
//!
//! Subcommands:
//! - `install`     : Install `VControlSvc` + `VControlWatchdog` under `%ProgramFiles%\V-Control`.
//! - `uninstall`   : Stop and remove both services from SCM.
//! - `run-console` : Run in foreground for development (Ctrl-C triggers BIOS Auto handback).
//! - `--probe`     : Print read-only hardware/WMI/NVML/HP-service JSON report (no personal data).
//! - `verify`      : Elevated interactive per-feature hardware verification for this board+BIOS.
//! - `status`      : Scripting CLI client -> `GetStatus` over `\\.\pipe\vcontrol-ipc`.
//! - `set-fans`    : Scripting CLI client -> `SetFans` over `\\.\pipe\vcontrol-ipc`.
//! - `profile`     : Scripting CLI client -> `ApplyProfile` over `\\.\pipe\vcontrol-ipc`.
//! - `set-gpu-power` / `set-mux` / `set-keyboard` : Scripting CLI clients over the pipe.
//! - (no args)     : Run under Windows Service Control Manager (`VControlSvc`).

mod cli;
mod heartbeat;
mod install;
mod ipc;
mod nvml;
mod omen_key;
mod security;
mod service_host;
mod services;
mod store;
mod thermal;
mod verify;
mod wmi;

use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::json;
use vcontrol_core::board;
use vcontrol_core::protocol::{Request, Response, Status};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::{
    SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT,
};

use crate::heartbeat::{heartbeat_path, now_unix_ms, touch_heartbeat, HeartbeatPayload};
use crate::ipc::{run_pipe_server, ShutdownSignal};
use crate::nvml::NvmlMonitor;
use crate::omen_key::OmenKeyListener;
use crate::security::OMEN_KEY_EVENT_NAME;
use crate::services::{FileSnapshotStore, UnbloatManager, Win32ServiceBackend};
use crate::store::{FileProfileStore, FileVerifiedStore, VerifiedStore};
use crate::thermal::{StdSleeper, ThermalController};
use crate::wmi::{SystemIdentity, WmiWorker};

static CONSOLE_SHUTDOWN: OnceLock<Arc<ShutdownSignal>> = OnceLock::new();

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> BOOL {
    if matches!(
        ctrl_type,
        CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT
    ) {
        if let Some(sig) = CONSOLE_SHUTDOWN.get() {
            sig.trigger();
            return BOOL(1);
        }
    }
    BOOL(0)
}

pub struct ServiceRuntime {
    wmi: WmiWorker,
    identity: SystemIdentity,
    thermal: Mutex<ThermalController<WmiWorker, StdSleeper, FileVerifiedStore, FileProfileStore>>,
    unbloat: UnbloatManager<Win32ServiceBackend, FileSnapshotStore>,
    nvml: NvmlMonitor,
}

impl ServiceRuntime {
    pub fn new() -> Self {
        let wmi = WmiWorker::spawn();
        let identity = wmi.read_system_identity().unwrap_or_default();
        let thermal = ThermalController::new(
            wmi.clone(),
            StdSleeper,
            FileVerifiedStore::default_path(),
            FileProfileStore::default_path(),
            identity.board_id.clone(),
            identity.bios_version.clone(),
        );
        let unbloat = UnbloatManager::new(
            Win32ServiceBackend::new(wmi.clone()),
            FileSnapshotStore::default_path(),
        );
        let nvml = NvmlMonitor::new();
        Self {
            wmi,
            identity,
            thermal: Mutex::new(thermal),
            unbloat,
            nvml,
        }
    }

    pub fn handle_request(&self, req: Request) -> Response {
        if !matches!(
            req,
            Request::GetStatus | Request::RunProbe | Request::RestoreAuto
        ) && verify::in_progress()
        {
            return Response::Error {
                code: vcontrol_core::protocol::ErrorCode::VerificationFailed,
                message: "Verification in progress".into(),
            };
        }
        match req {
            Request::GetStatus => Response::Status(self.build_status()),
            Request::RunProbe => Response::Probe(self.build_probe_report()),
            Request::SetThermalMode { mode } => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.set_mode(mode) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::RestoreAuto => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.restore_auto() {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::SetHpServiceState { name, disabled } => {
                match self.unbloat.set_service_state(&name, disabled) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::RollbackAllServices => match self.unbloat.rollback_all() {
                Ok(()) => Response::Ok,
                Err((code, message)) => Response::Error { code, message },
            },
            Request::SetFans { setting } => {
                let gpu_temp_c = self.nvml.read(false).temp_c;
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.set_fans(setting, gpu_temp_c) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::SetGpuPower { level } => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.set_gpu_power(level) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::SetKeyboard { keyboard } => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.set_keyboard(keyboard) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::SetMuxMode { mode } => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.set_mux_mode(mode) {
                    Ok(res) => {
                        if res.reboot_required {
                            eprintln!(
                                "vcontrol-service: MUX mode set to {mode:?} (return_code={}); reboot required",
                                res.return_code
                            );
                        }
                        Response::Ok
                    }
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Request::ApplyProfile { profile } => {
                let gpu_temp_c = self.nvml.read(false).temp_c;
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                match thermal.apply_profile(profile, gpu_temp_c) {
                    Ok(()) => Response::Ok,
                    Err((code, message)) => Response::Error { code, message },
                }
            }
        }
    }

    pub fn on_boot(&self) {
        let gpu_temp_c = self.nvml.read(false).temp_c;
        if let Ok(mut thermal) = self.thermal.lock() {
            let _ = thermal.reapply_persisted_profile(gpu_temp_c);
        }
    }

    pub fn on_suspend_or_shutdown(&self) {
        if let Ok(mut thermal) = self.thermal.lock() {
            let _ = thermal.on_suspend_or_shutdown();
        }
    }

    pub fn on_resume(&self) {
        let gpu_temp_c = self.nvml.read(false).temp_c;
        if let Ok(mut thermal) = self.thermal.lock() {
            let _ = thermal.on_resume(gpu_temp_c);
        }
    }

    pub fn tick_background(&self) -> HeartbeatPayload {
        // Only poll NVML from the background loop while a manual/curve/max fan override
        // is active, avoiding unnecessary wake-ups of a sleeping Optimus dGPU in Auto mode.
        let needs_gpu_sensor = self.thermal.lock().is_ok_and(|t| t.needs_auto_handback());
        let gpu_temp_c = if needs_gpu_sensor {
            self.nvml.read(false).temp_c
        } else {
            None
        };

        let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
        thermal.tick_background(gpu_temp_c);
        HeartbeatPayload {
            pid: std::process::id(),
            unix_ms: now_unix_ms(),
            board_id: thermal.board_id().to_string(),
            bios_version: thermal.bios_version().to_string(),
            mode_changed: thermal.mode_changed(),
            current_mode: thermal.current_mode(),
            fan_override_active: thermal.needs_auto_handback(),
            fan_setting: thermal.fan_setting(),
        }
    }

    fn build_status(&self) -> Status {
        let gpu = self.nvml.read(false);
        let services = self.unbloat.list_statuses();
        let has_snapshot = self.unbloat.has_snapshot();

        let (
            read_only,
            mode,
            fan_rpm,
            cpu_temp_c,
            fans,
            gpu_power_level,
            mux,
            keyboard,
            features,
            thermal_override,
        ) = {
            let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
            let features = thermal.effective_features();
            let ro = features.is_empty();
            let mode = thermal.read_mode();
            let rpm = thermal.read_fan_rpm();
            let cpu = thermal.read_cpu_temp_c();
            let fans = thermal.fan_setting();
            let gpu_p = thermal.read_gpu_power();
            let mux = thermal.read_mux_mode();
            let kb = thermal.read_keyboard();
            let ovr = thermal.thermal_override();
            (ro, mode, rpm, cpu, fans, gpu_p, mux, kb, features, ovr)
        };

        Status {
            board_id: self.identity.board_id.clone(),
            bios_version: self.identity.bios_version.clone(),
            model: self.identity.model.clone(),
            read_only,
            mode,
            fan_rpm,
            gpu_temp_c: gpu.temp_c,
            gpu_power_w: gpu.power_w,gpu_mhz:gpu.graphics_mhz,
            services,
            has_snapshot,
            cpu_temp_c,
            fans,
            gpu_power_level,
            mux,
            keyboard,
            features,
            thermal_override,
        }
    }

    /// Produces an anonymized, strictly read-only hardware/WMI/NVML/service report.
    /// Contains NO serial numbers, NO user names, and NO host names.
    pub fn build_probe_report(&self) -> serde_json::Value {
        let board_known = board::find(&self.identity.board_id).is_some();
        let local_verified = FileVerifiedStore::default_path().load();
        let features = board::effective_features(
            &self.identity.board_id,
            &self.identity.bios_version,
            local_verified.as_ref(),
        );
        let wmi_report = self.wmi.probe_readonly();
        let gpu = self.nvml.read(true);
        let services = self.unbloat.list_statuses();

        json!({
            "schema_version": 2,
            "service_version": env!("CARGO_PKG_VERSION"),
            "hardware": {
                "manufacturer": self.identity.manufacturer,
                "model": self.identity.model,
                "board_id": self.identity.board_id,
                "board_version": self.identity.board_version,
                "bios_version": self.identity.bios_version,
                "board_known": board_known,
                "writes_allowed": !features.is_empty(),
                "verified_features": features,
            },
            "wmi": wmi_report,
            "nvml": {
                "available": gpu.available,
                "gpu_temp_c": gpu.temp_c,
                "gpu_power_w": gpu.power_w,"gpu_mhz":gpu.graphics_mhz,
            },
            "hp_services": services,
            "ipc": {
                "pipe_name": vcontrol_core::protocol::PIPE_NAME,
                "omen_key_event": OMEN_KEY_EVENT_NAME,
            }
        })
    }

    pub fn shutdown_wmi(&self) {
        self.wmi.shutdown();
    }
}

impl Default for ServiceRuntime {
    fn default() -> Self {
        Self::new()
    }
}

pub fn run_service_runtime(
    runtime: Arc<ServiceRuntime>,
    shutdown: Arc<ShutdownSignal>,
) -> Result<(), String> {
    // Reapply persisted profile on boot if board+BIOS match and features are verified.
    runtime.on_boot();

    let omen_listener = OmenKeyListener::start(shutdown.flag());

    let hb_runtime = runtime.clone();
    let hb_shutdown = shutdown.flag();
    let hb_path = heartbeat_path();
    let hb_thread = thread::Builder::new()
        .name("vcontrol-heartbeat".into())
        .spawn(move || {
            while !hb_shutdown.load(std::sync::atomic::Ordering::Acquire) {
                let payload = hb_runtime.tick_background();
                let _ = touch_heartbeat(&hb_path, &payload);
                for _ in 0..10 {
                    if hb_shutdown.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        })
        .map_err(|e| format!("failed to spawn heartbeat thread: {e}"))?;

    let pipe_runtime = runtime.clone();
    let pipe_res = run_pipe_server(shutdown.clone(), move |req| {
        pipe_runtime.handle_request(req)
    });

    shutdown.trigger();
    let _ = hb_thread.join();
    omen_listener.join();
    runtime.shutdown_wmi();

    pipe_res
}

fn run_console() -> Result<(), String> {
    let shutdown = Arc::new(ShutdownSignal::new()?);
    let _ = CONSOLE_SHUTDOWN.set(shutdown.clone());
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), true);
    }

    let runtime = Arc::new(ServiceRuntime::new());
    let features = runtime
        .thermal
        .lock()
        .map(|t| t.effective_features())
        .unwrap_or_default();
    eprintln!(
        "vcontrol-service running in console mode on {} (board={}, bios={}, features={:?}). Press Ctrl-C to stop.",
        vcontrol_core::protocol::PIPE_NAME,
        runtime.identity.board_id,
        runtime.identity.bios_version,
        features,
    );

    let res = run_service_runtime(runtime.clone(), shutdown);
    runtime.on_suspend_or_shutdown();
    res
}

fn run_probe_cli() -> Result<(), String> {
    let runtime = ServiceRuntime::new();
    let report = runtime.build_probe_report();
    runtime.shutdown_wmi();
    let out = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("failed to serialize probe report: {e}"))?;
    println!("{out}");
    Ok(())
}

fn print_usage() {
    eprintln!(
        "V-Control Service & CLI ({})\n\
         Service management (elevated):\n\
           vcontrol-service install        Install VControlSvc + VControlWatchdog under Program Files\n\
           vcontrol-service ensure-running Ensure both services are installed and running\n\
           vcontrol-service uninstall      Stop and uninstall both Windows services\n\
           vcontrol-service verify         Interactive per-feature hardware verification\n\
           vcontrol-service run-console    Run in foreground for development\n\
           vcontrol-service --probe        Print read-only hardware/WMI JSON report (no personal data)\n\
           vcontrol-service                Run as Windows Service (started by SCM)\n\
         \n\
         Pipe CLI client (unprivileged, for scripting):\n\
           vcontrol-service status [--json]\n\
           vcontrol-service set-fans <auto|max|RPM|RPM0 RPM1|curve T:RPM,... [T:RPM,...]>\n\
           vcontrol-service profile <auto|performance|max|--file PATH|--json JSON>\n\
           vcontrol-service set-gpu-power <base|extra|boost>\n\
           vcontrol-service set-mux <hybrid|discrete>\n\
           vcontrol-service set-keyboard <on|off> [RRGGBB ...]",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str());
    let rest = if args.len() > 1 { &args[1..] } else { &[] };

    let result = match cmd {
        Some("install") => install::install_services(),
        Some("ensure-running") | Some("start") => install::ensure_services_running(),
        Some("uninstall") => install::uninstall_services(),
        Some("run-console") => run_console(),
        Some("--probe") | Some("probe") => run_probe_cli(),
        Some("verify-ui") => verify::wizard(
            rest.first().is_some_and(|s| s == "fan"),
            rest.get(1).map_or("EN", String::as_str),
        ),
        Some("verify") => verify::run_verify_cli(),
        Some("status") => cli::run_status_cli(rest),
        Some("set-fans") => cli::run_set_fans_cli(rest),
        Some("profile") => cli::run_profile_cli(rest),
        Some("set-gpu-power") => cli::run_set_gpu_power_cli(rest),
        Some("set-mux") => cli::run_set_mux_cli(rest),
        Some("set-keyboard") => cli::run_set_keyboard_cli(rest),
        Some("--help") | Some("-h") => {
            print_usage();
            Ok(())
        }
        Some(other) => {
            eprintln!("Unknown argument: {other}");
            print_usage();
            std::process::exit(2);
        }
        None => match service_host::start_windows_service() {
            Ok(()) => Ok(()),
            Err(e) => {
                eprintln!("Failed to connect to Windows Service Control Manager: {e}");
                print_usage();
                Err(e.to_string())
            }
        },
    };

    if let Err(err) = result {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}
