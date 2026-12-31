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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;
use vcontrol_core::board;
use vcontrol_core::control::FanSetting;
use vcontrol_core::protocol::{
    Command, ErrorCode, LifecycleState, Request, Response, Status, ThermalMode,
};
use windows::Win32::Foundation::BOOL;
use windows::Win32::System::Console::{
    SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT,
};

use windows_service::service::ServiceState;

use crate::heartbeat::{
    heartbeat_path, lifecycle_path, needs_crash_recovery, now_unix_ms, previous_heartbeat,
    read_lifecycle, touch_heartbeat, write_lifecycle, HeartbeatPayload,
};
use crate::ipc::{run_pipe_server, ShutdownSignal};
use crate::nvml::NvmlMonitor;
use crate::omen_key::OmenKeyListener;
use crate::security::OMEN_KEY_EVENT_NAME;
use crate::services::{FileSnapshotStore, UnbloatManager, Win32ServiceBackend};
use crate::store::{FileProfileStore, FileVerifiedStore, VerifiedStore};
use crate::thermal::{Reapply, StdSleeper, ThermalController};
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

#[derive(PartialEq, Eq)]
enum RunPhase {
    Starting,
    Running { profile_pending: bool },
    Suspended,
    Exiting,
}

const WATCHDOG_GRACE: Duration = Duration::from_secs(15);

#[derive(Default)]
struct WatchdogStatus {
    seen: bool,
    unavailable: bool,
}

impl WatchdogStatus {
    fn update(&mut self, state: ServiceState, uptime: Duration) {
        match state {
            ServiceState::Running => {
                self.seen = true;
                self.unavailable = false;
            }
            ServiceState::Stopped if self.seen || uptime >= WATCHDOG_GRACE => {
                self.unavailable = true;
            }
            _ => {}
        }
    }
}

type Controller = ThermalController<WmiWorker, StdSleeper, FileVerifiedStore, FileProfileStore>;

pub struct ServiceRuntime {
    // Acquire before thermal for transitions, hardware changes and heartbeat publication.
    // This prevents an in-flight tick/resume from undoing a clean handback.
    phase: Mutex<RunPhase>,
    pipe_ready: AtomicBool,
    wmi: WmiWorker,
    identity: SystemIdentity,
    thermal: Mutex<Controller>,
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
            phase: Mutex::new(RunPhase::Starting),
            pipe_ready: AtomicBool::new(false),
            wmi,
            identity,
            thermal: Mutex::new(thermal),
            unbloat,
            nvml,
        }
    }

    pub fn handle_request(&self, req: Command) -> Response {
        if !matches!(
            req,
            Command::Request(Request::GetStatus | Request::RunProbe | Request::RestoreAuto)
        ) && verify::in_progress()
        {
            return Response::Error {
                code: vcontrol_core::protocol::ErrorCode::VerificationFailed,
                message: "Verification in progress".into(),
            };
        }
        // Read-only requests can spend several seconds in service enumeration.
        // They must not prevent the heartbeat or SCM events from making progress.
        if let Command::Request(inner @ (Request::GetStatus | Request::RunProbe)) = req {
            return self.handle_existing_request(inner);
        }
        let mut phase = self.phase.lock().expect("phase mutex poisoned");
        // A UI command may arrive just after ensure-running committed, before
        // the first background tick has observed the transition.
        if *phase == RunPhase::Starting
            && read_lifecycle(&lifecycle_path()).is_ok_and(|s| !s.user_shutdown)
        {
            *phase = RunPhase::Running {
                profile_pending: true,
            };
        }
        let RunPhase::Running { profile_pending } = &mut *phase else {
            return Response::Error {
                code: ErrorCode::Os,
                message: "Service starting, suspended or exiting".into(),
            };
        };
        match req {
            Command::ShutdownAll { saved_autostart } => {
                let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
                *profile_pending = false;
                let result = thermal.prepare_shutdown(|| self.commit_shutdown(saved_autostart));
                match result {
                    Ok(()) => {
                        *phase = RunPhase::Exiting;
                        Response::Ok
                    }
                    Err((code, message)) => Response::Error { code, message },
                }
            }
            Command::Request(req) => {
                // A newer user choice takes precedence over a deferred profile.
                if matches!(
                    req,
                    Request::RestoreAuto
                        | Request::SetThermalMode { .. }
                        | Request::SetFans { .. }
                        | Request::SetGpuPower { .. }
                        | Request::ApplyProfile { .. }
                ) {
                    *profile_pending = false;
                }
                self.handle_existing_request(req)
            }
        }
    }

    fn handle_existing_request(&self, req: Request) -> Response {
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

    fn clean_heartbeat(&self) -> HeartbeatPayload {
        HeartbeatPayload {
            clean_exit: true,
            pid: std::process::id(),
            unix_ms: now_unix_ms(),
            board_id: self.identity.board_id.clone(),
            bios_version: self.identity.bios_version.clone(),
            mode_changed: false,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: false,
            fan_setting: FanSetting::Auto,
            last_manual_rpm: None,
        }
    }

    fn persist_shutdown(&self, saved_autostart: Option<bool>) -> Result<(), String> {
        let path = lifecycle_path();
        let previous = read_lifecycle(&path)?;
        let state = LifecycleState {
            user_shutdown: true,
            saved_autostart: saved_autostart
                .or(previous.saved_autostart.filter(|_| previous.user_shutdown)),
            updated_unix_secs: now_unix_ms() / 1000,
        };
        touch_heartbeat(&heartbeat_path(), &self.clean_heartbeat())?;
        write_lifecycle(&path, &state)
    }

    fn commit_shutdown(&self, saved_autostart: Option<bool>) -> Result<(), String> {
        if let Err(err) = install::manual_shutdown(false, || self.persist_shutdown(saved_autostart))
        {
            touch_heartbeat(
                &heartbeat_path(),
                &HeartbeatPayload {
                    clean_exit: false,
                    ..self.clean_heartbeat()
                },
            )
            .map_err(|e| format!("{err}; heartbeat rollback failed: {e}"))?;
            return Err(err);
        }
        Ok(())
    }

    fn on_boot(&self, paused: bool) -> Result<(), String> {
        let mut phase = self.phase.lock().expect("phase mutex poisoned");
        // Preserve the crashed PID and its targets until Auto is verified.
        if let Some(hb) =
            previous_heartbeat()?.filter(|hb| needs_crash_recovery(hb, std::process::id()))
        {
            let mut thermal = self.thermal.lock().map_err(|_| "thermal mutex poisoned")?;
            if hb.board_id.eq_ignore_ascii_case(&self.identity.board_id)
                && hb.bios_version == self.identity.bios_version
            {
                thermal.recover_last_target(hb.manual_target());
            }
            thermal.restore_auto().map_err(|(_, err)| err)?;
        }
        touch_heartbeat(
            &heartbeat_path(),
            &HeartbeatPayload {
                clean_exit: false,
                ..self.clean_heartbeat()
            },
        )?;
        if !paused {
            *phase = RunPhase::Running {
                profile_pending: true,
            };
        }
        Ok(())
    }

    fn handback(&self) -> Result<(), String> {
        let mut thermal = self.thermal.lock().map_err(|_| "thermal mutex poisoned")?;
        thermal
            .prepare_shutdown(|| touch_heartbeat(&heartbeat_path(), &self.clean_heartbeat()))
            .map_err(|(_, err)| err)
    }

    pub fn suspend(&self) -> Result<(), String> {
        let mut phase = self.phase.lock().map_err(|_| "phase mutex poisoned")?;
        if let RunPhase::Running { profile_pending } = &mut *phase {
            // A failed handback leaves the loop running solely to retry safety work.
            *profile_pending = false;
            self.handback()?;
            *phase = RunPhase::Suspended;
        }
        Ok(())
    }

    fn finish(&self) -> Result<(), String> {
        let mut phase = self.phase.lock().map_err(|_| "phase mutex poisoned")?;
        if *phase == RunPhase::Exiting {
            return Ok(());
        }
        *phase = RunPhase::Exiting;
        self.handback()
    }

    pub fn on_resume(&self) {
        let mut phase = self.phase.lock().expect("phase mutex poisoned");
        if *phase != RunPhase::Suspended {
            return;
        }
        let mut live = self.clean_heartbeat();
        live.clean_exit = false;
        if let Err(err) = touch_heartbeat(&heartbeat_path(), &live) {
            eprintln!("resume heartbeat: {err}");
        }
        *phase = RunPhase::Running {
            profile_pending: true,
        };
    }

    fn tick_background(
        &self,
        watchdog: &mut WatchdogStatus,
        uptime: Duration,
        shutdown: &ShutdownSignal,
    ) -> Result<(), String> {
        let mut phase = self.phase.lock().expect("phase mutex poisoned");
        if matches!(*phase, RunPhase::Suspended | RunPhase::Exiting) {
            return Ok(());
        }
        if read_lifecycle(&lifecycle_path())?.user_shutdown {
            if *phase != RunPhase::Starting || uptime >= WATCHDOG_GRACE {
                shutdown.trigger();
            }
            return Ok(());
        }
        if *phase == RunPhase::Starting {
            *phase = RunPhase::Running {
                profile_pending: true,
            };
        }
        let RunPhase::Running { profile_pending } = &mut *phase else {
            return Ok(());
        };
        if let Ok(state) = install::watchdog_state() {
            watchdog.update(state, uptime);
        }
        let mut thermal = self.thermal.lock().expect("thermal mutex poisoned");
        if watchdog.unavailable {
            thermal.on_suspend_or_shutdown().map_err(|(_, err)| err)?;
        }
        let reapply = *profile_pending
            && self.pipe_ready.load(Ordering::Acquire)
            && !watchdog.unavailable
            && !shutdown.is_triggered()
            && !verify::in_progress();
        let gpu_temp_c = if reapply || thermal.needs_auto_handback() {
            self.nvml.read(false).temp_c
        } else {
            None
        };

        if reapply {
            *profile_pending =
                thermal.reapply_persisted_profile(gpu_temp_c) == Reapply::WaitingForSensors;
        }
        thermal.tick_background(gpu_temp_c);
        let payload = HeartbeatPayload {
            clean_exit: false,
            pid: std::process::id(),
            unix_ms: now_unix_ms(),
            board_id: thermal.board_id().to_string(),
            bios_version: thermal.bios_version().to_string(),
            mode_changed: thermal.mode_changed(),
            current_mode: thermal.current_mode(),
            fan_override_active: thermal.needs_auto_handback(),
            fan_setting: thermal.fan_setting(),
            last_manual_rpm: thermal.last_manual_rpm(),
        };
        touch_heartbeat(&heartbeat_path(), &payload)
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
            gpu_power_w: gpu.power_w,
            gpu_mhz: gpu.graphics_mhz,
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
    resuming: bool,
) -> Result<(), String> {
    let result = run_active_service(&runtime, &shutdown, resuming);
    shutdown.trigger();
    runtime.shutdown_wmi();
    result
}

fn run_active_service(
    runtime: &Arc<ServiceRuntime>,
    shutdown: &Arc<ShutdownSignal>,
    resuming: bool,
) -> Result<(), String> {
    let paused = read_lifecycle(&lifecycle_path())?.user_shutdown;
    if paused && !resuming {
        return Ok(());
    }
    runtime.on_boot(paused)?;

    let omen_listener = OmenKeyListener::start(shutdown.flag());

    let hb_runtime = runtime.clone();
    let hb_shutdown = shutdown.clone();
    let hb_thread = thread::Builder::new()
        .name("vcontrol-heartbeat".into())
        .spawn(move || {
            let mut watchdog = WatchdogStatus::default();
            let boot = Instant::now();
            while !hb_shutdown.is_triggered() {
                if let Err(err) =
                    hb_runtime.tick_background(&mut watchdog, boot.elapsed(), &hb_shutdown)
                {
                    eprintln!("background safety tick: {err}");
                }
                for _ in 0..10 {
                    if hb_shutdown.is_triggered() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        })
        .map_err(|e| format!("failed to spawn heartbeat thread: {e}"));

    let hb_thread = match hb_thread {
        Ok(thread) => thread,
        Err(err) => {
            shutdown.trigger();
            let handback = runtime.finish();
            omen_listener.join();
            return handback.and(Err(err));
        }
    };
    let pipe_runtime = runtime.clone();
    let pipe_res = run_pipe_server(shutdown.clone(), &runtime.pipe_ready, move |req| {
        pipe_runtime.handle_request(req)
    });

    shutdown.trigger();
    let _ = hb_thread.join();
    let handback = runtime.finish();
    omen_listener.join();

    handback.and(pipe_res)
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

    run_service_runtime(runtime, shutdown, false)
}

fn shutdown_all_cli(args: &[String]) -> Result<(), String> {
    let saved_autostart = match args {
        [] => None,
        [flag, value] if flag == "--saved-autostart" => Some(
            value
                .parse::<bool>()
                .map_err(|_| "expected true or false")?,
        ),
        _ => return Err("usage: shutdown-all [--saved-autostart true|false]".into()),
    };
    match cli::send_pipe_request(&Command::ShutdownAll { saved_autostart }) {
        Ok(Response::Ok) => return Ok(()),
        Ok(Response::Error { message, .. }) => return Err(message),
        Ok(_) => return Err("unexpected ShutdownAll response".into()),
        Err(err) if !security::is_elevated() => {
            return Err(format!("{err}; fallback requires elevation"))
        }
        Err(err) => eprintln!("IPC unavailable: {err}; using elevated SCM fallback"),
    }
    if verify::in_progress() {
        return Err("Verification in progress".into());
    }
    // Never construct a competing controller until SCM has confirmed both stops.
    install::manual_shutdown(true, || offline_handback(saved_autostart))
}

fn offline_handback(saved_autostart: Option<bool>) -> Result<(), String> {
    let runtime = ServiceRuntime::new();
    let result = (|| {
        runtime.wmi.lock_until_shutdown()?;
        if verify::in_progress() {
            return Err("Verification in progress".into());
        }
        if runtime.identity.board_id.is_empty() || runtime.identity.bios_version.is_empty() {
            return Err("Cannot determine live board and BIOS for fallback handback".into());
        }
        let mut thermal = runtime
            .thermal
            .lock()
            .map_err(|_| "thermal mutex poisoned")?;
        if let Some(hb) = previous_heartbeat()?.filter(|hb| {
            !hb.clean_exit
                && hb.board_id == runtime.identity.board_id
                && hb.bios_version == runtime.identity.bios_version
        }) {
            thermal.recover_last_target(hb.manual_target());
        }
        thermal
            .prepare_shutdown(|| runtime.persist_shutdown(saved_autostart))
            .map_err(|(_, err)| err)
    })();
    runtime.shutdown_wmi();
    result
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
           vcontrol-service shutdown-all [--saved-autostart true|false]\n\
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
        Some("shutdown-all") => shutdown_all_cli(rest),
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

#[cfg(test)]
mod runtime_tests {
    use super::*;

    #[test]
    fn stopped_watchdog_after_grace_or_after_first_observation_requires_auto() {
        let mut status = WatchdogStatus::default();
        status.update(ServiceState::Stopped, Duration::from_secs(14));
        assert!(!status.unavailable);
        status.update(ServiceState::Stopped, WATCHDOG_GRACE);
        assert!(status.unavailable);
        status.update(ServiceState::Running, WATCHDOG_GRACE);
        assert!(!status.unavailable);

        let mut early = WatchdogStatus::default();
        early.update(ServiceState::Running, Duration::ZERO);
        early.update(ServiceState::Stopped, Duration::from_secs(1));
        assert!(early.unavailable);
    }
}
