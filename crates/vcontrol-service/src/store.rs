//! Admin-only persistent stores under `%ProgramData%\V-Control`:
//! - `verified.json`: per-(board_id, bios_version) verified `Feature` list written by `verify`.
//! - `last-profile.json`: last applied `Profile`, reapplied safely on boot/resume.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use vcontrol_core::board::VerifiedFeaturesFile;
use vcontrol_core::control::Profile;
use vcontrol_core::protocol;

use crate::heartbeat::{now_unix_ms, program_data_file, write_atomic_json};
use crate::security::{ensure_admin_dir, is_elevated, lock_admin_dir};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedProfile {
    pub version: u32,
    pub board_id: String,
    pub bios_version: String,
    pub saved_unix_ms: u64,
    pub profile: Profile,
}

pub trait VerifiedStore: Send + Sync {
    fn load(&self) -> Option<VerifiedFeaturesFile>;
    fn save(&self, record: &VerifiedFeaturesFile) -> Result<(), String>;
}

pub trait ProfileStore: Send + Sync {
    fn load(&self) -> Option<PersistedProfile>;
    fn save(&self, board_id: &str, bios_version: &str, profile: &Profile) -> Result<(), String>;
}

pub struct FileVerifiedStore {
    path: PathBuf,
}

impl FileVerifiedStore {
    pub fn default_path() -> Self {
        Self {
            path: program_data_file(protocol::VERIFIED_FILE),
        }
    }

    #[allow(dead_code)]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl VerifiedStore for FileVerifiedStore {
    fn load(&self) -> Option<VerifiedFeaturesFile> {
        let data = std::fs::read_to_string(&self.path).ok()?;
        let parsed = serde_json::from_str::<VerifiedFeaturesFile>(&data).ok()?;
        if parsed.version != 1 {
            return None;
        }
        Some(parsed)
    }

    fn save(&self, record: &VerifiedFeaturesFile) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            ensure_admin_dir(parent)?;
            if is_elevated() {
                lock_admin_dir(parent)?;
            }
        }
        write_atomic_json(&self.path, record)
    }
}

pub struct FileProfileStore {
    path: PathBuf,
}

impl FileProfileStore {
    pub fn default_path() -> Self {
        Self {
            path: program_data_file(protocol::LAST_PROFILE_FILE),
        }
    }

    #[allow(dead_code)]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl ProfileStore for FileProfileStore {
    fn load(&self) -> Option<PersistedProfile> {
        let data = std::fs::read_to_string(&self.path).ok()?;
        let parsed = serde_json::from_str::<PersistedProfile>(&data).ok()?;
        if parsed.version != 1 {
            return None;
        }
        Some(parsed)
    }

    fn save(&self, board_id: &str, bios_version: &str, profile: &Profile) -> Result<(), String> {
        let payload = PersistedProfile {
            version: 1,
            board_id: board_id.to_string(),
            bios_version: bios_version.to_string(),
            saved_unix_ms: now_unix_ms(),
            profile: profile.clone(),
        };
        write_atomic_json(&self.path, &payload)
    }
}

#[cfg(test)]
pub mod test_support {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    pub struct MemoryVerifiedStore {
        pub record: Arc<Mutex<Option<VerifiedFeaturesFile>>>,
    }

    impl VerifiedStore for MemoryVerifiedStore {
        fn load(&self) -> Option<VerifiedFeaturesFile> {
            self.record.lock().unwrap().clone()
        }

        fn save(&self, record: &VerifiedFeaturesFile) -> Result<(), String> {
            *self.record.lock().unwrap() = Some(record.clone());
            Ok(())
        }
    }

    #[derive(Clone, Default)]
    pub struct MemoryProfileStore {
        pub saved: Arc<Mutex<Option<PersistedProfile>>>,
    }

    impl ProfileStore for MemoryProfileStore {
        fn load(&self) -> Option<PersistedProfile> {
            self.saved.lock().unwrap().clone()
        }

        fn save(&self, board_id: &str, bios_version: &str, profile: &Profile) -> Result<(), String> {
            *self.saved.lock().unwrap() = Some(PersistedProfile {
                version: 1,
                board_id: board_id.to_string(),
                bios_version: bios_version.to_string(),
                saved_unix_ms: 1,
                profile: profile.clone(),
            });
            Ok(())
        }
    }
}
