//! Simulated in-memory backend for `--demo` development mode.
//! Clearly labelled as fake data; never touches real Windows services or WMI.

use std::collections::HashMap;
use vcontrol_core::catalog::HP_SERVICES;
use vcontrol_core::control::{
    CurvePoint, FanSetting, Feature, GpuPower, Keyboard, MuxMode, CPU_OVERRIDE_C, GPU_OVERRIDE_C,
    MAX_MANUAL_RPM, MIN_MANUAL_RPM,
};
use vcontrol_core::protocol::{ErrorCode, Request, Response, ServiceStatus, Status, ThermalMode};

use crate::settings::default_balanced_curve;

const MB: u64 = 1024 * 1024;

struct DemoServiceEntry {
    status: ServiceStatus,
    original_ram_bytes: u64,
    snapshot_disabled: Option<bool>,
}

pub struct DemoBackend {
    board_id: String,
    bios_version: String,
    model: String,
    locked_simulation: bool,
    override_simulation: bool,
    tick: u32,
    mode: ThermalMode,
    fans: FanSetting,
    fan_rpm: Vec<u32>,
    cpu_temp_c: u32,
    gpu_temp_c: u32,
    gpu_power_w: f32,
    gpu_power_level: GpuPower,
    mux: MuxMode,
    keyboard: Keyboard,
    has_snapshot: bool,
    services: Vec<DemoServiceEntry>,
}

impl DemoBackend {
    pub fn new() -> Self {
        let ram_by_name: HashMap<&str, u64> = HashMap::from([
            ("HpTouchpointAnalyticsService", 88 * MB + 400 * 1024),
            ("HPDiagsCap", 34 * MB + 200 * 1024),
            ("HPNetworkCap", 26 * MB + 800 * 1024),
            ("HPAppHelperCap", 41 * MB + 600 * 1024),
            ("HPSysInfoCap", 29 * MB + 100 * 1024),
            ("HPOmenCap", 98 * MB + 900 * 1024),
        ]);

        let services = HP_SERVICES
            .iter()
            .map(|svc| {
                let ram = *ram_by_name.get(svc.name).unwrap_or(&(24 * MB));
                DemoServiceEntry {
                    status: ServiceStatus {
                        name: svc.name.to_string(),
                        installed: true,
                        running: true,
                        disabled: false,
                        ram_bytes: ram,
                        verified: true,
                    },
                    original_ram_bytes: ram,
                    snapshot_disabled: None,
                }
            })
            .collect();

        let balanced_l = default_balanced_curve();
        let balanced_r = vec![
            CurvePoint {
                temp_c: 45,
                rpm: 2400,
            },
            CurvePoint {
                temp_c: 60,
                rpm: 3200,
            },
            CurvePoint {
                temp_c: 75,
                rpm: 4200,
            },
            CurvePoint {
                temp_c: 85,
                rpm: 5200,
            },
        ];
        let mut backend = Self {
            board_id: "8BD4".to_string(),
            bios_version: "F.32".to_string(),
            model: "HP Victus 16-s0xxx [DEMO]".to_string(),
            locked_simulation: false,
            override_simulation: false,
            tick: 0,
            mode: ThermalMode::Auto,
            fans: FanSetting::Curve {
                points: [balanced_l, balanced_r],
            },
            fan_rpm: vec![3200, 3500],
            cpu_temp_c: 64,
            gpu_temp_c: 52,
            gpu_power_w: 28.4,
            gpu_power_level: GpuPower::Extra,
            mux: MuxMode::Hybrid,
            keyboard: Keyboard {
                on: true,
                zones: [
                    [0xFF, 0xDD, 0x00],
                    [0xFF, 0xDD, 0x00],
                    [0xF5, 0xF5, 0xF7],
                    [0xFF, 0xDD, 0x00],
                ],
            },
            has_snapshot: false,
            services,
        };
        backend.recompute_telemetry();
        backend
    }

    pub fn set_override_simulation(&mut self, active: bool) {
        self.override_simulation = active;
        self.recompute_telemetry();
    }

    pub fn set_locked_simulation(&mut self, locked: bool) {
        self.locked_simulation = locked;
    }

    fn active_features(&self) -> Vec<Feature> {
        if self.locked_simulation {
            Vec::new()
        } else {
            vec![
                Feature::Thermal,
                Feature::Fan,
                Feature::GpuPower,
                Feature::Keyboard,
                Feature::Mux,
            ]
        }
    }

    fn has_feature(&self, f: Feature) -> bool {
        self.active_features().contains(&f)
    }

    fn recompute_telemetry(&mut self) {
        let wave = ((self.tick as f32) * 0.45).sin();
        let wave2 = ((self.tick as f32) * 0.31 + 1.1).cos();

        if self.override_simulation {
            self.cpu_temp_c = CPU_OVERRIDE_C + 2 + if wave > 0.0 { 1 } else { 0 };
            self.gpu_temp_c = GPU_OVERRIDE_C + 2;
            self.gpu_power_w = 78.5 + wave * 2.1;
            self.fan_rpm = vec![6000, 6100];
            return;
        }

        let base_cpu = match self.mode {
            ThermalMode::Auto => 63.0,
            ThermalMode::Performance => 71.0,
            ThermalMode::Max => 58.0,
        };
        let (base_gpu_t, base_gpu_w) = match self.gpu_power_level {
            GpuPower::Base => (48.0, 18.5),
            GpuPower::Extra => (54.0, 34.2),
            GpuPower::Boost => (61.0, 56.8),
        };
        self.cpu_temp_c = (base_cpu + wave * 3.0).round().clamp(36.0, 88.0) as u32;
        self.gpu_temp_c = (base_gpu_t + wave2 * 2.5).round().clamp(32.0, 82.0) as u32;
        self.gpu_power_w = (base_gpu_w + wave * 1.8).max(8.0);

        let hot = self.cpu_temp_c.max(self.gpu_temp_c);
        let jitter = (wave * 40.0).round() as i32;
        self.fan_rpm = match &self.fans {
            FanSetting::Auto => {
                let base = match self.mode {
                    ThermalMode::Auto => 2800,
                    ThermalMode::Performance => 3900,
                    ThermalMode::Max => 5600,
                };
                vec![
                    ((base + jitter) as u32).clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM),
                    ((base + 200 - jitter) as u32).clamp(MIN_MANUAL_RPM, MAX_MANUAL_RPM),
                ]
            }
            FanSetting::Max => vec![5900, 6000],
            FanSetting::Manual { rpm } => vec![rpm[0], rpm[1]],
            FanSetting::Curve { points } => {
                let l = eval_curve(&points[0], hot);
                let r = eval_curve(&points[1], hot);
                vec![l, r]
            }
        };
    }

    pub fn status(&self) -> Status {
        let thermal_override = self.override_simulation
            || self.cpu_temp_c >= CPU_OVERRIDE_C
            || self.gpu_temp_c >= GPU_OVERRIDE_C;
        Status {
            board_id: self.board_id.clone(),
            bios_version: self.bios_version.clone(),
            model: self.model.clone(),
            read_only: self.locked_simulation,
            mode: Some(self.mode),
            fan_rpm: self.fan_rpm.clone(),
            gpu_temp_c: Some(self.gpu_temp_c),
            gpu_power_w: Some(self.gpu_power_w),gpu_mhz:None,
            services: self.services.iter().map(|e| e.status.clone()).collect(),
            has_snapshot: self.has_snapshot,
            cpu_temp_c: Some(self.cpu_temp_c),
            fans: self.fans.clone(),
            gpu_power_level: Some(self.gpu_power_level),
            mux: Some(self.mux),
            keyboard: Some(self.keyboard),
            features: self.active_features(),
            thermal_override,
        }
    }

    pub fn handle(&mut self, request: Request) -> Response {
        match request {
            Request::GetStatus => {
                self.tick = self.tick.wrapping_add(1);
                self.recompute_telemetry();
                Response::Status(self.status())
            }
            Request::RunProbe => Response::Probe(serde_json::json!({
                "demo": true,
                "note": "Simulated probe output from vcontrol-ui --demo (not real hardware data).",
                "board_id": self.board_id,
                "bios_version": self.bios_version,
                "model": self.model,
                "wmi_classes": ["hpqBIntM", "hpqBEvnt", "hpqBDataIn", "hpqBDataOut4"],
                "read_only": self.locked_simulation,
                "features": self.active_features(),
                "fan_rpm_sample": self.fan_rpm,
                "cpu_temp_c": self.cpu_temp_c,
                "gpu_temp_c": self.gpu_temp_c,
                "gpu_power_w": self.gpu_power_w
            })),
            Request::SetThermalMode { mode } => {
                if !self.has_feature(Feature::Thermal) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "Thermal feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                self.mode = mode;
                self.recompute_telemetry();
                Response::Ok
            }
            Request::RestoreAuto => {
                if !self.has_feature(Feature::Thermal) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "Thermal feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                self.mode = ThermalMode::Auto;
                self.fans = FanSetting::Auto;
                self.recompute_telemetry();
                Response::Ok
            }
            Request::SetFans { setting } => {
                if !self.has_feature(Feature::Fan) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "Fan feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                if let Err(msg) = setting.validate() {
                    return Response::Error {
                        code: ErrorCode::BadRequest,
                        message: msg,
                    };
                }
                self.fans = setting;
                self.recompute_telemetry();
                Response::Ok
            }
            Request::SetGpuPower { level } => {
                if !self.has_feature(Feature::GpuPower) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "GPU power feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                self.gpu_power_level = level;
                self.recompute_telemetry();
                Response::Ok
            }
            Request::SetKeyboard { keyboard } => {
                if !self.has_feature(Feature::Keyboard) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "Keyboard feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                self.keyboard = keyboard;
                Response::Ok
            }
            Request::SetMuxMode { mode } => {
                if !self.has_feature(Feature::Mux) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "MUX feature not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                self.mux = mode;
                Response::Ok
            }
            Request::ApplyProfile { profile } => {
                if !self.has_feature(Feature::Thermal) && !self.has_feature(Feature::Fan) {
                    return Response::Error {
                        code: ErrorCode::ReadOnlyBoard,
                        message: "Hardware writes not verified. Run vcontrol-service.exe verify."
                            .into(),
                    };
                }
                if let Err(msg) = profile.fans.validate() {
                    return Response::Error {
                        code: ErrorCode::BadRequest,
                        message: msg,
                    };
                }
                if self.has_feature(Feature::Thermal) {
                    self.mode = profile.thermal;
                }
                if self.has_feature(Feature::Fan) {
                    self.fans = profile.fans;
                }
                if self.has_feature(Feature::GpuPower) {
                    if let Some(level) = profile.gpu_power {
                        self.gpu_power_level = level;
                    }
                }
                self.recompute_telemetry();
                Response::Ok
            }
            Request::SetHpServiceState { name, disabled } => {
                let exists = self
                    .services
                    .iter()
                    .any(|e| e.status.name.eq_ignore_ascii_case(&name));
                if !exists {
                    return Response::Error {
                        code: ErrorCode::NotWhitelisted,
                        message: format!("Service '{name}' is not in the HP whitelist."),
                    };
                }

                if disabled && !self.has_snapshot {
                    for e in &mut self.services {
                        e.snapshot_disabled = Some(e.status.disabled);
                    }
                    self.has_snapshot = true;
                }

                if let Some(entry) = self
                    .services
                    .iter_mut()
                    .find(|e| e.status.name.eq_ignore_ascii_case(&name))
                {
                    entry.status.disabled = disabled;
                    entry.status.running = !disabled;
                    entry.status.ram_bytes = if disabled {
                        0
                    } else {
                        entry.original_ram_bytes
                    };
                }
                Response::Ok
            }
            Request::RollbackAllServices => {
                if self.has_snapshot {
                    for e in &mut self.services {
                        let orig_disabled = e.snapshot_disabled.unwrap_or(false);
                        e.status.disabled = orig_disabled;
                        e.status.running = !orig_disabled;
                        e.status.ram_bytes = if orig_disabled {
                            0
                        } else {
                            e.original_ram_bytes
                        };
                    }
                    self.has_snapshot = false;
                }
                Response::Ok
            }
        }
    }
}

pub fn eval_curve(points: &[CurvePoint], temp_c: u32) -> u32 {
    if points.is_empty() {
        return MIN_MANUAL_RPM;
    }
    if temp_c <= points[0].temp_c {
        return points[0].rpm;
    }
    let last = points[points.len() - 1];
    if temp_c >= last.temp_c {
        return last.rpm;
    }
    for w in points.windows(2) {
        if temp_c >= w[0].temp_c && temp_c <= w[1].temp_c {
            let dt = (w[1].temp_c - w[0].temp_c).max(1) as f32;
            let t = (temp_c - w[0].temp_c) as f32 / dt;
            let rpm = w[0].rpm as f32 + t * (w[1].rpm as f32 - w[0].rpm as f32);
            return (rpm / 100.0).round() as u32 * 100;
        }
    }
    last.rpm
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::builtin_profiles;

    #[test]
    fn demo_supports_all_new_controls_and_locking() {
        let mut demo = DemoBackend::new();
        assert!(!demo.status().read_only);
        assert_eq!(demo.status().features.len(), 5);

        // Manual fan update works and validates range
        assert!(matches!(
            demo.handle(Request::SetFans {
                setting: FanSetting::Manual { rpm: [0, 3000] }
            }),
            Response::Error {
                code: ErrorCode::BadRequest,
                ..
            }
        ));
        assert!(matches!(
            demo.handle(Request::SetFans {
                setting: FanSetting::Manual { rpm: [3400, 3800] }
            }),
            Response::Ok
        ));
        assert_eq!(demo.status().fan_rpm, vec![3400, 3800]);

        // GPU, Keyboard, MUX, Profile
        assert!(matches!(
            demo.handle(Request::SetGpuPower {
                level: GpuPower::Boost
            }),
            Response::Ok
        ));
        assert_eq!(demo.status().gpu_power_level, Some(GpuPower::Boost));

        let kb = Keyboard {
            on: false,
            zones: [[10, 20, 30]; 4],
        };
        assert!(matches!(
            demo.handle(Request::SetKeyboard { keyboard: kb }),
            Response::Ok
        ));
        assert_eq!(demo.status().keyboard, Some(kb));

        assert!(matches!(
            demo.handle(Request::SetMuxMode {
                mode: MuxMode::Discrete
            }),
            Response::Ok
        ));
        assert_eq!(demo.status().mux, Some(MuxMode::Discrete));

        let quiet = builtin_profiles().into_iter().next().unwrap();
        assert!(matches!(
            demo.handle(Request::ApplyProfile { profile: quiet }),
            Response::Ok
        ));

        // Locking blocks hardware writes
        demo.set_locked_simulation(true);
        assert!(demo.status().features.is_empty());
        assert!(matches!(
            demo.handle(Request::SetThermalMode {
                mode: ThermalMode::Max
            }),
            Response::Error {
                code: ErrorCode::ReadOnlyBoard,
                ..
            }
        ));

        // Override forces thermal_override flag and max fan speed
        demo.set_override_simulation(true);
        let st = demo.status();
        assert!(st.thermal_override);
        assert!(st.cpu_temp_c.unwrap() >= CPU_OVERRIDE_C);
    }

    #[test]
    fn demo_disable_and_rollback_works() {
        let mut demo = DemoBackend::new();
        assert!(!demo.status().has_snapshot);

        let res = demo.handle(Request::SetHpServiceState {
            name: "HPDiagsCap".into(),
            disabled: true,
        });
        assert!(matches!(res, Response::Ok));
        let st = demo.status();
        assert!(st.has_snapshot);
        let diags = st.services.iter().find(|s| s.name == "HPDiagsCap").unwrap();
        assert!(diags.disabled);
        assert_eq!(diags.ram_bytes, 0);

        assert!(matches!(
            demo.handle(Request::RollbackAllServices),
            Response::Ok
        ));
        let st = demo.status();
        assert!(!st.has_snapshot);
        let diags = st.services.iter().find(|s| s.name == "HPDiagsCap").unwrap();
        assert!(!diags.disabled);
        assert!(diags.ram_bytes > 0);
    }
}
