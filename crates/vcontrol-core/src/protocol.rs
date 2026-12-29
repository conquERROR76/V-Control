//! IPC contract: one JSON value per line over the named pipe.
//! The service accepts only these commands. There is no raw WMI passthrough.
use crate::control::{Feature, FanSetting, GpuPower, Keyboard, MuxMode, Profile};
use serde::{Deserialize, Serialize};

pub const PIPE_NAME: &str = r"\\.\pipe\vcontrol-ipc";
/// Touched by the service once per second; the watchdog reads it.
pub const HEARTBEAT_FILE: &str = r"V-Control\heartbeat"; // relative to %ProgramData%
pub const SNAPSHOT_FILE: &str = r"V-Control\services.snapshot.json"; // relative to %ProgramData%
pub const VERIFIED_FILE: &str = r"V-Control\verified.json"; // relative to %ProgramData%
pub const LAST_PROFILE_FILE: &str = r"V-Control\last-profile.json"; // relative to %ProgramData%
pub const MAX_REQUEST_BYTES: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalMode {
    Auto,
    Performance,
    Max,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", content = "args")]
pub enum Request {
    GetStatus,
    RunProbe,
    SetThermalMode { mode: ThermalMode },
    RestoreAuto,
    /// `disabled = false` restores the start type recorded in the snapshot.
    SetHpServiceState { name: String, disabled: bool },
    RollbackAllServices,
    SetFans { setting: FanSetting },
    SetGpuPower { level: GpuPower },
    SetKeyboard { keyboard: Keyboard },
    /// Takes effect after a reboot.
    SetMuxMode { mode: MuxMode },
    ApplyProfile { profile: Profile },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum Response {
    Status(Status),
    Probe(serde_json::Value),
    Ok,
    Error { code: ErrorCode, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    BadRequest,
    ReadOnlyBoard,
    NotWhitelisted,
    VerificationFailed,
    Os,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    pub board_id: String,
    pub bios_version: String,
    pub model: String,
    /// True when hardware writes are refused (unknown or unverified board).
    pub read_only: bool,
    pub mode: Option<ThermalMode>,
    pub fan_rpm: Vec<u32>,
    pub gpu_temp_c: Option<u32>,
    pub gpu_power_w: Option<f32>,
    #[serde(default)] pub gpu_mhz:Option<u32>,
    pub services: Vec<ServiceStatus>,
    pub has_snapshot: bool,
    #[serde(default)]
    pub cpu_temp_c: Option<u32>,
    #[serde(default)]
    pub fans: FanSetting,
    #[serde(default)]
    pub gpu_power_level: Option<GpuPower>,
    #[serde(default)]
    pub mux: Option<MuxMode>,
    #[serde(default)]
    pub keyboard: Option<Keyboard>,
    /// Write features usable on this board and BIOS right now.
    #[serde(default)]
    pub features: Vec<Feature>,
    /// True while the temperature override holds the fans at maximum.
    #[serde(default)]
    pub thermal_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub name: String,
    pub installed: bool,
    pub running: bool,
    pub disabled: bool,
    /// Working set of the service process; 0 when stopped.
    pub ram_bytes: u64,
    /// False when the binary path or signature check failed: never modify it.
    pub verified: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_wire_format() {
        let r = Request::SetHpServiceState { name: "HPDiagsCap".into(), disabled: true };
        let s = serde_json::to_string(&r).unwrap();
        assert_eq!(s, r#"{"cmd":"SetHpServiceState","args":{"name":"HPDiagsCap","disabled":true}}"#);
        assert_eq!(serde_json::from_str::<Request>(&s).unwrap(), r);
        assert!(serde_json::from_str::<Request>(r#"{"cmd":"RawWmi"}"#).is_err());
    }
}
