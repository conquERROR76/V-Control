//! UnbloatHP service manager: strict whitelist (`catalog::HP_SERVICES`),
//! DriverStore `hp*` path + Authenticode/Catalog signature verification,
//! admin-only snapshot, and safe rollback.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use vcontrol_core::catalog;
use vcontrol_core::protocol::{self, ErrorCode, ServiceStatus};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfig2W,
    QueryServiceConfigW, QueryServiceStatusEx, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_STATUS_PROCESS_INFO, SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG, SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
    SERVICE_CONTROL_STOP, SERVICE_DELAYED_AUTO_START_INFO, SERVICE_DEMAND_START, SERVICE_DISABLED,
    SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
    SERVICE_START_TYPE, SERVICE_STATUS, SERVICE_STATUS_PROCESS, SERVICE_STOP, SERVICE_STOPPED,
    StartServiceW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

use crate::heartbeat::{program_data_file, write_atomic_json};
use crate::security::{pwstr_to_string, to_wide_null, verify_hp_service_binary};
use crate::wmi::WmiWorker;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartType {
    Auto,
    DelayedAuto,
    Manual,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawServiceInfo {
    pub installed: bool,
    pub running: bool,
    pub start_type: StartType,
    pub ram_bytes: u64,
    pub binary_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotEntry {
    pub original_start_type: StartType,
    pub was_running: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceSnapshot {
    pub version: u32,
    pub entries: BTreeMap<String, SnapshotEntry>,
}

/// Abstraction over Windows SCM + binary verification for deterministic unit tests.
pub trait ServiceBackend: Send + Sync {
    fn query_service(&self, name: &str) -> Result<RawServiceInfo, String>;
    fn verify_binary(&self, binary_path: &str) -> bool;
    fn stop_service(&self, name: &str) -> Result<(), String>;
    fn start_service(&self, name: &str) -> Result<(), String>;
    fn set_start_type(&self, name: &str, start_type: StartType) -> Result<(), String>;
}

/// Abstraction over snapshot persistence.
pub trait SnapshotStore: Send + Sync {
    fn load(&self) -> Result<Option<ServiceSnapshot>, String>;
    fn save(&self, snapshot: &ServiceSnapshot) -> Result<(), String>;
    fn exists(&self) -> bool;
}

pub struct UnbloatManager<B: ServiceBackend, S: SnapshotStore> {
    backend: B,
    store: S,
}

impl<B: ServiceBackend, S: SnapshotStore> UnbloatManager<B, S> {
    pub fn new(backend: B, store: S) -> Self {
        Self { backend, store }
    }

    pub fn has_snapshot(&self) -> bool {
        self.store.exists()
    }

    /// Queries only whitelisted HP services (`catalog::HP_SERVICES`).
    pub fn list_statuses(&self) -> Vec<ServiceStatus> {
        catalog::HP_SERVICES
            .iter()
            .map(|svc| match self.backend.query_service(svc.name) {
                Ok(info) if info.installed => {
                    let verified = self.backend.verify_binary(&info.binary_path);
                    ServiceStatus {
                        name: svc.name.to_string(),
                        installed: true,
                        running: info.running,
                        disabled: info.start_type == StartType::Disabled,
                        ram_bytes: if info.running { info.ram_bytes } else { 0 },
                        verified,
                    }
                }
                _ => ServiceStatus {
                    name: svc.name.to_string(),
                    installed: false,
                    running: false,
                    disabled: false,
                    ram_bytes: 0,
                    verified: false,
                },
            })
            .collect()
    }

    /// Enables (restores from snapshot) or disables a single whitelisted HP service.
    pub fn set_service_state(
        &self,
        requested_name: &str,
        disabled: bool,
    ) -> Result<(), (ErrorCode, String)> {
        let Some(entry) = catalog::lookup(requested_name) else {
            return Err((
                ErrorCode::NotWhitelisted,
                format!("service '{requested_name}' is not in the HP service whitelist"),
            ));
        };
        let canonical = entry.name;

        let info = self
            .backend
            .query_service(canonical)
            .map_err(|e| (ErrorCode::Os, e))?;
        if !info.installed {
            return Err((
                ErrorCode::Os,
                format!("service '{canonical}' is not installed"),
            ));
        }

        if !self.backend.verify_binary(&info.binary_path) {
            return Err((
                ErrorCode::VerificationFailed,
                format!(
                    "service '{canonical}' failed DriverStore hp* path or signature verification"
                ),
            ));
        }

        if disabled {
            self.disable_verified(canonical, &info)
        } else {
            self.restore_verified(canonical)
        }
    }

    fn disable_verified(
        &self,
        canonical: &str,
        info: &RawServiceInfo,
    ) -> Result<(), (ErrorCode, String)> {
        let mut snapshot = self
            .store
            .load()
            .map_err(|e| (ErrorCode::Os, e))?
            .unwrap_or_else(|| ServiceSnapshot {
                version: 1,
                entries: BTreeMap::new(),
            });
        snapshot.version = 1;

        // Never overwrite an original recorded start type, and never record Disabled
        // as an original start type.
        if !snapshot.entries.contains_key(canonical) && info.start_type != StartType::Disabled {
            snapshot.entries.insert(
                canonical.to_string(),
                SnapshotEntry {
                    original_start_type: info.start_type,
                    was_running: info.running,
                },
            );
            self.store.save(&snapshot).map_err(|e| (ErrorCode::Os, e))?;
        }

        if info.running {
            self.backend
                .stop_service(canonical)
                .map_err(|e| (ErrorCode::Os, e))?;
        }

        self.backend
            .set_start_type(canonical, StartType::Disabled)
            .map_err(|e| (ErrorCode::Os, e))
    }

    fn restore_verified(&self, canonical: &str) -> Result<(), (ErrorCode, String)> {
        let snapshot = self
            .store
            .load()
            .map_err(|e| (ErrorCode::Os, e))?
            .ok_or_else(|| {
                (
                    ErrorCode::BadRequest,
                    "no service snapshot found to restore from".to_string(),
                )
            })?;

        let saved = snapshot.entries.get(canonical).ok_or_else(|| {
            (
                ErrorCode::BadRequest,
                format!("service '{canonical}' has no recorded original state in snapshot"),
            )
        })?;

        if saved.original_start_type == StartType::Disabled {
            return Err((
                ErrorCode::VerificationFailed,
                format!("snapshot entry for '{canonical}' has invalid original start type Disabled"),
            ));
        }

        self.backend
            .set_start_type(canonical, saved.original_start_type)
            .map_err(|e| (ErrorCode::Os, e))?;

        if saved.was_running {
            self.backend
                .start_service(canonical)
                .map_err(|e| (ErrorCode::Os, e))?;
        }

        Ok(())
    }

    /// Restores every valid, whitelisted, verified service present in the snapshot.
    /// The snapshot file is treated as untrusted: non-whitelisted names, `Disabled`
    /// targets, and services failing binary verification are never modified.
    pub fn rollback_all(&self) -> Result<(), (ErrorCode, String)> {
        let Some(snapshot) = self.store.load().map_err(|e| (ErrorCode::Os, e))? else {
            return Ok(());
        };

        let mut errors = Vec::new();
        for (raw_name, saved) in &snapshot.entries {
            // Untrusted input guard: strictly enforce whitelist.
            let Some(whitelisted) = catalog::lookup(raw_name) else {
                continue;
            };
            if saved.original_start_type == StartType::Disabled {
                continue;
            }
            let canonical = whitelisted.name;

            let info = match self.backend.query_service(canonical) {
                Ok(i) if i.installed => i,
                Ok(_) => continue,
                Err(e) => {
                    errors.push(format!("{canonical}: {e}"));
                    continue;
                }
            };

            if !self.backend.verify_binary(&info.binary_path) {
                errors.push(format!("{canonical}: verification failed"));
                continue;
            }

            if let Err(e) = self
                .backend
                .set_start_type(canonical, saved.original_start_type)
            {
                errors.push(format!("{canonical} set_start_type: {e}"));
                continue;
            }

            if saved.was_running {
                if let Err(e) = self.backend.start_service(canonical) {
                    errors.push(format!("{canonical} start: {e}"));
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err((ErrorCode::Os, errors.join("; ")))
        }
    }
}

/// Snapshot store backed by `%ProgramData%\V-Control\services.snapshot.json`.
pub struct FileSnapshotStore {
    path: PathBuf,
}

impl FileSnapshotStore {
    pub fn default_path() -> Self {
        Self {
            path: program_data_file(protocol::SNAPSHOT_FILE),
        }
    }

    #[allow(dead_code)]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl SnapshotStore for FileSnapshotStore {
    fn load(&self) -> Result<Option<ServiceSnapshot>, String> {
        if !self.path.exists() {
            return Ok(None);
        }
        let data = std::fs::read_to_string(&self.path)
            .map_err(|e| format!("failed to read snapshot {}: {e}", self.path.display()))?;
        let parsed: ServiceSnapshot = serde_json::from_str(&data)
            .map_err(|e| format!("failed to parse snapshot {}: {e}", self.path.display()))?;
        Ok(Some(parsed))
    }

    fn save(&self, snapshot: &ServiceSnapshot) -> Result<(), String> {
        write_atomic_json(&self.path, snapshot)
    }

    fn exists(&self) -> bool {
        self.path.is_file()
    }
}

/// Real Windows SCM backend.
pub struct Win32ServiceBackend {
    wmi: WmiWorker,
}

impl Win32ServiceBackend {
    pub fn new(wmi: WmiWorker) -> Self {
        Self { wmi }
    }
}

struct ScHandleGuard(SC_HANDLE);
impl Drop for ScHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Valid SCM or service handle owned by this guard.
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

impl Win32ServiceBackend {
    fn open_scm() -> Result<ScHandleGuard, String> {
        // SAFETY: Opens local SCM for connecting to services.
        let handle = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }
            .map_err(|e| format!("OpenSCManagerW failed: {e}"))?;
        Ok(ScHandleGuard(handle))
    }

    fn open_service(scm: SC_HANDLE, name: &str, access: u32) -> Result<Option<ScHandleGuard>, String> {
        let wide = to_wide_null(name);
        // SAFETY: `scm` is valid and `wide` is NUL-terminated.
        match unsafe { OpenServiceW(scm, PCWSTR(wide.as_ptr()), access) } {
            Ok(h) => Ok(Some(ScHandleGuard(h))),
            Err(e) if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() => Ok(None),
            Err(e) => Err(format!("OpenServiceW({name}) failed: {e}")),
        }
    }

    fn process_working_set(&self, pid: u32) -> u64 {
        if pid == 0 {
            return 0;
        }
        // SAFETY: Read-only query of process memory info.
        let direct = unsafe {
            let proc_handle = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                pid,
            )
            .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid));
            match proc_handle {
                Ok(h) => {
                    let mut counters = PROCESS_MEMORY_COUNTERS::default();
                    let ok = K32GetProcessMemoryInfo(
                        h,
                        &mut counters,
                        std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                    )
                    .as_bool();
                    let _ = CloseHandle(h);
                    if ok {
                        counters.WorkingSetSize as u64
                    } else {
                        0
                    }
                }
                Err(_) => 0,
            }
        };
        if direct > 0 {
            direct
        } else {
            // Fallback for non-elevated --probe / dev mode querying LocalSystem services.
            self.wmi.read_process_working_set(pid)
        }
    }

    fn query_delayed_auto(svc: SC_HANDLE) -> bool {
        let mut info = SERVICE_DELAYED_AUTO_START_INFO::default();
        let mut needed: u32 = 0;
        let buf = unsafe {
            std::slice::from_raw_parts_mut(
                std::ptr::addr_of_mut!(info).cast::<u8>(),
                std::mem::size_of::<SERVICE_DELAYED_AUTO_START_INFO>(),
            )
        };
        // SAFETY: `buf` matches `SERVICE_DELAYED_AUTO_START_INFO`.
        unsafe {
            QueryServiceConfig2W(
                svc,
                SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                Some(buf),
                &mut needed,
            )
            .is_ok()
                && info.fDelayedAutostart.as_bool()
        }
    }
}

impl ServiceBackend for Win32ServiceBackend {
    fn query_service(&self, name: &str) -> Result<RawServiceInfo, String> {
        let scm = Self::open_scm()?;
        let Some(svc) = Self::open_service(scm.0, name, SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS)?
        else {
            return Ok(RawServiceInfo {
                installed: false,
                running: false,
                start_type: StartType::Manual,
                ram_bytes: 0,
                binary_path: String::new(),
            });
        };

        // Query status (running + PID).
        let mut ssp = SERVICE_STATUS_PROCESS::default();
        let mut bytes_needed: u32 = 0;
        let ssp_buf = unsafe {
            std::slice::from_raw_parts_mut(
                std::ptr::addr_of_mut!(ssp).cast::<u8>(),
                std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
            )
        };
        unsafe {
            QueryServiceStatusEx(svc.0, SC_STATUS_PROCESS_INFO, Some(ssp_buf), &mut bytes_needed)
                .map_err(|e| format!("QueryServiceStatusEx({name}) failed: {e}"))?;
        }
        let running = ssp.dwCurrentState == SERVICE_RUNNING;
        let ram_bytes = if running {
            self.process_working_set(ssp.dwProcessId)
        } else {
            0
        };

        // Query config (start type + binary path).
        let mut cfg_needed: u32 = 0;
        unsafe {
            let res = QueryServiceConfigW(svc.0, None, 0, &mut cfg_needed);
            if let Err(e) = res {
                if e.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() {
                    return Err(format!("QueryServiceConfigW({name}) size probe failed: {e}"));
                }
            }
        }
        let mut cfg_buf = vec![0u8; cfg_needed.max(64) as usize];
        let cfg_ptr = cfg_buf.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        unsafe {
            QueryServiceConfigW(svc.0, Some(cfg_ptr), cfg_buf.len() as u32, &mut cfg_needed)
                .map_err(|e| format!("QueryServiceConfigW({name}) failed: {e}"))?;
            let cfg = &*cfg_ptr;
            let binary_path = pwstr_to_string(cfg.lpBinaryPathName);
            let start_type = match cfg.dwStartType {
                SERVICE_AUTO_START => {
                    if Self::query_delayed_auto(svc.0) {
                        StartType::DelayedAuto
                    } else {
                        StartType::Auto
                    }
                }
                SERVICE_DEMAND_START => StartType::Manual,
                SERVICE_DISABLED => StartType::Disabled,
                _ => StartType::Manual,
            };

            Ok(RawServiceInfo {
                installed: true,
                running,
                start_type,
                ram_bytes,
                binary_path,
            })
        }
    }

    fn verify_binary(&self, binary_path: &str) -> bool {
        verify_hp_service_binary(binary_path)
    }

    fn stop_service(&self, name: &str) -> Result<(), String> {
        let scm = Self::open_scm()?;
        let Some(svc) = Self::open_service(scm.0, name, SERVICE_STOP | SERVICE_QUERY_STATUS)? else {
            return Ok(());
        };
        let mut status = SERVICE_STATUS::default();
        unsafe {
            let _ = ControlService(svc.0, SERVICE_CONTROL_STOP, &mut status);
        }

        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            let mut ssp = SERVICE_STATUS_PROCESS::default();
            let mut needed = 0u32;
            let buf = unsafe {
                std::slice::from_raw_parts_mut(
                    std::ptr::addr_of_mut!(ssp).cast::<u8>(),
                    std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
                )
            };
            unsafe {
                if QueryServiceStatusEx(svc.0, SC_STATUS_PROCESS_INFO, Some(buf), &mut needed)
                    .is_ok()
                    && ssp.dwCurrentState == SERVICE_STOPPED
                {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
        Err(format!("timed out waiting for service '{name}' to stop"))
    }

    fn start_service(&self, name: &str) -> Result<(), String> {
        let scm = Self::open_scm()?;
        let Some(svc) = Self::open_service(scm.0, name, SERVICE_START | SERVICE_QUERY_STATUS)?
        else {
            return Err(format!("service '{name}' does not exist"));
        };
        unsafe {
            match StartServiceW(svc.0, None) {
                Ok(()) => {}
                // Rollback may meet a service that was already restored on its own.
                Err(e) if e.code() == ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => return Ok(()),
                Err(e) => return Err(format!("StartServiceW({name}) failed: {e}")),
            }
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            let mut ssp = SERVICE_STATUS_PROCESS::default();
            let mut needed = 0u32;
            let buf = unsafe {
                std::slice::from_raw_parts_mut(
                    std::ptr::addr_of_mut!(ssp).cast::<u8>(),
                    std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
                )
            };
            unsafe {
                if QueryServiceStatusEx(svc.0, SC_STATUS_PROCESS_INFO, Some(buf), &mut needed)
                    .is_ok()
                    && ssp.dwCurrentState == SERVICE_RUNNING
                {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }

    fn set_start_type(&self, name: &str, start_type: StartType) -> Result<(), String> {
        let scm = Self::open_scm()?;
        let Some(svc) = Self::open_service(scm.0, name, SERVICE_CHANGE_CONFIG)? else {
            return Err(format!("service '{name}' does not exist"));
        };
        let (win_start, delayed) = match start_type {
            StartType::Auto => (SERVICE_AUTO_START, Some(false)),
            StartType::DelayedAuto => (SERVICE_AUTO_START, Some(true)),
            StartType::Manual => (SERVICE_DEMAND_START, None),
            StartType::Disabled => (SERVICE_DISABLED, None),
        };

        unsafe {
            ChangeServiceConfigW(
                svc.0,
                windows::Win32::System::Services::ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                SERVICE_START_TYPE(win_start.0),
                windows::Win32::System::Services::SERVICE_ERROR(SERVICE_NO_CHANGE),
                PCWSTR::null(),
                PCWSTR::null(),
                None,
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
                PCWSTR::null(),
            )
            .map_err(|e| format!("ChangeServiceConfigW({name}) failed: {e}"))?;

            if let Some(is_delayed) = delayed {
                let info = SERVICE_DELAYED_AUTO_START_INFO {
                    fDelayedAutostart: is_delayed.into(),
                };
                let _ = ChangeServiceConfig2W(
                    svc.0,
                    SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                    Some(std::ptr::addr_of!(info).cast()),
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct FakeBackend {
        services: Arc<Mutex<BTreeMap<String, (RawServiceInfo, bool)>>>,
        ops: Arc<Mutex<Vec<String>>>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                services: Arc::new(Mutex::new(BTreeMap::new())),
                ops: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn insert(&self, name: &str, start_type: StartType, running: bool, verified: bool) {
            self.services.lock().unwrap().insert(
                name.to_string(),
                (
                    RawServiceInfo {
                        installed: true,
                        running,
                        start_type,
                        ram_bytes: if running { 64 * 1024 * 1024 } else { 0 },
                        binary_path: format!(
                            r"C:\Windows\System32\DriverStore\FileRepository\hpcustom.inf\x64\{name}.exe"
                        ),
                    },
                    verified,
                ),
            );
        }

        fn get(&self, name: &str) -> RawServiceInfo {
            self.services.lock().unwrap().get(name).unwrap().0.clone()
        }

        fn ops(&self) -> Vec<String> {
            self.ops.lock().unwrap().clone()
        }
    }

    impl ServiceBackend for FakeBackend {
        fn query_service(&self, name: &str) -> Result<RawServiceInfo, String> {
            if let Some((info, _)) = self.services.lock().unwrap().get(name) {
                Ok(info.clone())
            } else {
                Ok(RawServiceInfo {
                    installed: false,
                    running: false,
                    start_type: StartType::Manual,
                    ram_bytes: 0,
                    binary_path: String::new(),
                })
            }
        }

        fn verify_binary(&self, binary_path: &str) -> bool {
            self.services
                .lock()
                .unwrap()
                .values()
                .find(|(info, _)| info.binary_path == binary_path)
                .is_some_and(|(_, verified)| *verified)
        }

        fn stop_service(&self, name: &str) -> Result<(), String> {
            self.ops.lock().unwrap().push(format!("stop:{name}"));
            if let Some((info, _)) = self.services.lock().unwrap().get_mut(name) {
                info.running = false;
                info.ram_bytes = 0;
            }
            Ok(())
        }

        fn start_service(&self, name: &str) -> Result<(), String> {
            self.ops.lock().unwrap().push(format!("start:{name}"));
            if let Some((info, _)) = self.services.lock().unwrap().get_mut(name) {
                info.running = true;
            }
            Ok(())
        }

        fn set_start_type(&self, name: &str, start_type: StartType) -> Result<(), String> {
            self.ops
                .lock()
                .unwrap()
                .push(format!("config:{name}:{start_type:?}"));
            if let Some((info, _)) = self.services.lock().unwrap().get_mut(name) {
                info.start_type = start_type;
            }
            Ok(())
        }
    }

    #[derive(Clone, Default)]
    struct MemorySnapshotStore {
        data: Arc<Mutex<Option<ServiceSnapshot>>>,
    }

    impl SnapshotStore for MemorySnapshotStore {
        fn load(&self) -> Result<Option<ServiceSnapshot>, String> {
            Ok(self.data.lock().unwrap().clone())
        }

        fn save(&self, snapshot: &ServiceSnapshot) -> Result<(), String> {
            *self.data.lock().unwrap() = Some(snapshot.clone());
            Ok(())
        }

        fn exists(&self) -> bool {
            self.data.lock().unwrap().is_some()
        }
    }

    #[test]
    fn rejects_windows_services_and_unverified_binaries() {
        let backend = FakeBackend::new();
        backend.insert("hpatchmon", StartType::Auto, true, true);
        backend.insert("HPDiagsCap", StartType::Auto, true, false);
        let store = MemorySnapshotStore::default();
        let mgr = UnbloatManager::new(backend.clone(), store);

        let err = mgr.set_service_state("hpatchmon", true).unwrap_err();
        assert_eq!(err.0, ErrorCode::NotWhitelisted);

        let err = mgr.set_service_state("HPDiagsCap", true).unwrap_err();
        assert_eq!(err.0, ErrorCode::VerificationFailed);
        assert!(backend.ops().is_empty());
    }

    #[test]
    fn snapshot_never_overwrites_original_with_disabled_and_restores_cleanly() {
        let backend = FakeBackend::new();
        backend.insert("HPDiagsCap", StartType::DelayedAuto, true, true);
        backend.insert("HPOmenCap", StartType::Auto, true, true);
        let store = MemorySnapshotStore::default();
        let mgr = UnbloatManager::new(backend.clone(), store.clone());

        // First disable records original DelayedAuto + was_running=true
        mgr.set_service_state("HPDiagsCap", true).unwrap();
        assert_eq!(backend.get("HPDiagsCap").start_type, StartType::Disabled);
        assert!(!backend.get("HPDiagsCap").running);

        // Second disable must NOT overwrite snapshot original_start_type with Disabled
        mgr.set_service_state("HPDiagsCap", true).unwrap();
        let snap = store.load().unwrap().unwrap();
        assert_eq!(
            snap.entries["HPDiagsCap"],
            SnapshotEntry {
                original_start_type: StartType::DelayedAuto,
                was_running: true
            }
        );

        // Restore reinstates DelayedAuto and restarts it
        mgr.set_service_state("HPDiagsCap", false).unwrap();
        assert_eq!(backend.get("HPDiagsCap").start_type, StartType::DelayedAuto);
        assert!(backend.get("HPDiagsCap").running);
    }

    #[test]
    fn untrusted_snapshot_ignores_non_whitelisted_and_disabled_entries_on_rollback() {
        let backend = FakeBackend::new();
        backend.insert("hpatchmon", StartType::Manual, false, true);
        backend.insert("shpamsvc", StartType::Manual, false, true);
        backend.insert("HPNetworkCap", StartType::Disabled, false, true);
        backend.insert("HPSysInfoCap", StartType::Disabled, false, true);

        let store = MemorySnapshotStore::default();
        let mut tampered = ServiceSnapshot {
            version: 1,
            entries: BTreeMap::new(),
        };
        tampered.entries.insert(
            "hpatchmon".into(),
            SnapshotEntry {
                original_start_type: StartType::Auto,
                was_running: true,
            },
        );
        tampered.entries.insert(
            "shpamsvc".into(),
            SnapshotEntry {
                original_start_type: StartType::Auto,
                was_running: true,
            },
        );
        tampered.entries.insert(
            "HPNetworkCap".into(),
            SnapshotEntry {
                original_start_type: StartType::Auto,
                was_running: true,
            },
        );
        tampered.entries.insert(
            "HPSysInfoCap".into(),
            SnapshotEntry {
                original_start_type: StartType::Disabled,
                was_running: false,
            },
        );
        store.save(&tampered).unwrap();

        let mgr = UnbloatManager::new(backend.clone(), store);
        mgr.rollback_all().unwrap();

        // Non-whitelisted Windows services must NEVER be touched
        assert_eq!(backend.get("hpatchmon").start_type, StartType::Manual);
        assert!(!backend.get("hpatchmon").running);
        assert_eq!(backend.get("shpamsvc").start_type, StartType::Manual);
        assert!(!backend.get("shpamsvc").running);
        // Valid whitelisted service restored
        assert_eq!(backend.get("HPNetworkCap").start_type, StartType::Auto);
        assert!(backend.get("HPNetworkCap").running);
        // Tampered Disabled target ignored
        assert_eq!(backend.get("HPSysInfoCap").start_type, StartType::Disabled);
    }
}
