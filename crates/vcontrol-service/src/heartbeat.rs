//! Heartbeat file writer (`%ProgramData%\V-Control\heartbeat`).
//! Touched once per second by `vcontrol-service` and monitored by `vcontrol-watchdog`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
pub use vcontrol_core::protocol::Heartbeat as HeartbeatPayload;
use vcontrol_core::protocol::{self, LifecycleState};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

use crate::security::{ensure_admin_dir, path_to_wide_null};

pub fn lifecycle_path() -> PathBuf {
    heartbeat_path().with_file_name(protocol::LIFECYCLE_FILE)
}

pub fn read_lifecycle(path: &Path) -> Result<LifecycleState, String> {
    match std::fs::read(path) {
        Ok(data) => {
            serde_json::from_slice(&data).map_err(|e| format!("invalid {}: {e}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LifecycleState::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

pub fn write_lifecycle(path: &Path, state: &LifecycleState) -> Result<(), String> {
    write_json(path, state, true)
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

pub fn previous_heartbeat() -> Result<Option<HeartbeatPayload>, String> {
    // The deployed protocol uses "heartbeat". Also accept "heartbeat.json"
    // without allowing an older copy to override a more recent clean exit.
    let path = heartbeat_path();
    let mut latest: Option<HeartbeatPayload> = None;
    for candidate in [&path, &path.with_extension("json")] {
        let data = match std::fs::read(candidate) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("cannot read {}: {e}", candidate.display())),
        };
        let hb: HeartbeatPayload = serde_json::from_slice(&data)
            .map_err(|e| format!("invalid {}: {e}", candidate.display()))?;
        if latest.as_ref().is_none_or(|old| hb.unix_ms > old.unix_ms) {
            latest = Some(hb);
        }
    }
    Ok(latest)
}

pub fn needs_crash_recovery(hb: &HeartbeatPayload, pid: u32) -> bool {
    use vcontrol_core::{control::FanSetting, protocol::ThermalMode};
    !hb.clean_exit
        && hb.pid != pid
        && (hb.mode_changed
            || hb
                .current_mode
                .is_some_and(|mode| mode != ThermalMode::Auto)
            || hb.fan_override_active
            || !matches!(hb.fan_setting, FanSetting::Auto)
            || hb.manual_target().is_some())
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn write_atomic_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write_json(path, value, false)
}

fn write_json<T: Serialize>(path: &Path, value: &T, ui_readable: bool) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_admin_dir(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| format!("failed to serialize json for {}: {e}", path.display()))?;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "{}.{}.{}.tmp",
        std::process::id(),
        now_unix_ms(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::File::create_new(&tmp)
        .map_err(|e| format!("failed to create {}: {e}", tmp.display()))?;
    file.write_all(&bytes)
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if ui_readable {
        file.sync_all()
            .map_err(|e| format!("sync {}: {e}", tmp.display()))?;
    }
    drop(file);
    let src = path_to_wide_null(&tmp);
    if ui_readable {
        use windows::Win32::Security::{
            SetFileSecurityW, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        };
        // Grant only this file to interactive readers. Keep verified.json,
        // profiles, snapshots and the directory itself restricted.
        let sd = crate::security::OwnedSecurityDescriptor::from_sddl(
            "D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;IU)",
        )?;
        unsafe {
            SetFileSecurityW(
                PCWSTR(src.as_ptr()),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                sd.raw(),
            )
            .ok()
            .map_err(|e| format!("lifecycle ACL: {e}"))?;
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recover_only_dirty_overrides_from_other_processes() {
        use vcontrol_core::{control::FanSetting, protocol::ThermalMode};
        let mut hb = HeartbeatPayload {
            pid: 7,
            unix_ms: 1,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            clean_exit: false,
            mode_changed: false,
            current_mode: Some(ThermalMode::Auto),
            fan_override_active: false,
            fan_setting: FanSetting::Auto,
            last_manual_rpm: None,
        };
        assert!(!needs_crash_recovery(&hb, 8));
        hb.current_mode = Some(ThermalMode::Performance);
        assert!(needs_crash_recovery(&hb, 8));
        hb.current_mode = Some(ThermalMode::Auto);
        hb.fan_setting = FanSetting::Manual { rpm: [3500, 4100] };
        assert!(needs_crash_recovery(&hb, 8));
        assert!(!needs_crash_recovery(&hb, 7));
        hb.clean_exit = true;
        assert!(!needs_crash_recovery(&hb, 8));
    }

    #[test]
    fn atomic_lifecycle_round_trip_and_replace() {
        // Give the unelevated test writer DELETE_CHILD on its private fixture
        // directory so it can rename files protected by the production DACL.
        let dir = std::env::current_exe().unwrap().with_file_name(format!(
            "lifecycle-test-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        let sd = crate::security::OwnedSecurityDescriptor::from_sddl(
            "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)",
        )
        .unwrap();
        let wide = path_to_wide_null(&dir);
        unsafe {
            windows::Win32::Storage::FileSystem::CreateDirectoryW(
                PCWSTR(wide.as_ptr()),
                Some(&sd.as_security_attributes()),
            )
            .unwrap();
        }
        let path = dir.join(protocol::LIFECYCLE_FILE);
        assert_eq!(read_lifecycle(&path).unwrap(), LifecycleState::default());
        for user_shutdown in [true, false] {
            let state = LifecycleState {
                user_shutdown,
                saved_autostart: Some(false),
                updated_unix_secs: 42,
            };
            write_lifecycle(&path, &state).unwrap();
            assert_eq!(read_lifecycle(&path).unwrap(), state);
        }
    }
}
