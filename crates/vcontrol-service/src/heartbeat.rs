//! Heartbeat file writer (`%ProgramData%\V-Control\heartbeat`).
//! Touched once per second by `vcontrol-service` and monitored by `vcontrol-watchdog`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use vcontrol_core::control::FanSetting;
use vcontrol_core::protocol::{self, ThermalMode};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

use crate::security::{ensure_admin_dir, path_to_wide_null};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeartbeatPayload {
    pub pid: u32,
    pub unix_ms: u64,
    pub board_id: String,
    pub bios_version: String,
    pub mode_changed: bool,
    pub current_mode: Option<ThermalMode>,
    /// True whenever Max, Manual, Curve, or temperature override is actively controlling fans.
    #[serde(default)]
    pub fan_override_active: bool,
    #[serde(default)]
    pub fan_setting: FanSetting,
}

pub fn program_data_file(relative: &str) -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join(relative)
}

pub fn heartbeat_path() -> PathBuf {
    program_data_file(protocol::HEARTBEAT_FILE)
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn write_atomic_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_admin_dir(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("failed to serialize json for {}: {e}", path.display()))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)
        .map_err(|e| format!("failed to write temp file {}: {e}", tmp.display()))?;

    let src = path_to_wide_null(&tmp);
    let dst = path_to_wide_null(path);
    // SAFETY: Both paths are NUL-terminated UTF-16 buffers.
    unsafe {
        MoveFileExW(
            PCWSTR(src.as_ptr()),
            PCWSTR(dst.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(|e| format!("MoveFileExW({}) failed: {e}", path.display()))?;
    }
    Ok(())
}

pub fn touch_heartbeat(path: &Path, payload: &HeartbeatPayload) -> Result<(), String> {
    write_atomic_json(path, payload)
}
