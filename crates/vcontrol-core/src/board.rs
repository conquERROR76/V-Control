//! Board allow-list and per-feature verification gate.
//! Anything not compiled into `boards/*.json` or verified in the admin-only
//! `%ProgramData%\V-Control\verified.json` for the exact `(board_id, bios_version)`
//! pair stays read-only.
use serde::{Deserialize, Serialize};

use crate::control::Feature;

const EMBEDDED: &[&str] = &[include_str!("../../../boards/8BD4.json")];

#[derive(Debug, Clone, Deserialize)]
pub struct Board {
    pub board_id: String,
    pub marketing_name: String,
    pub verified_bios_versions: Vec<String>,
    pub write_verified: bool,
    #[serde(default)]
    pub verified_features: Vec<Feature>,
}

/// Admin-only local verification record written by `vcontrol-service verify`
/// to `%ProgramData%\V-Control\verified.json`. Bound strictly to one
/// `(board_id, bios_version)` pair so a BIOS update requires re-verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedFeaturesFile {
    pub version: u32,
    pub board_id: String,
    pub bios_version: String,
    pub verified_unix_ms: u64,
    pub features: Vec<Feature>,
}

/// Boards are compiled in so an unprivileged user cannot drop in a profile
/// that unlocks hardware writes.
pub fn find(board_id: &str) -> Option<Board> {
    EMBEDDED
        .iter()
        .filter_map(|s| serde_json::from_str::<Board>(s).ok())
        .find(|b| b.board_id.eq_ignore_ascii_case(board_id))
}

/// Features verified and compiled into `boards/*.json` for this exact `(board_id, bios)`.
pub fn compiled_features(board_id: &str, bios: &str) -> Vec<Feature> {
    let Some(board) = find(board_id) else {
        return Vec::new();
    };
    if !board.verified_bios_versions.iter().any(|v| v == bios) {
        return Vec::new();
    }
    if !board.verified_features.is_empty() {
        let mut out = board.verified_features;
        out.sort();
        out.dedup();
        return out;
    }
    if board.write_verified {
        return vec![Feature::Thermal, Feature::Fan];
    }
    Vec::new()
}

/// Effective write features allowed right now for `(board_id, bios)`:
/// union of compiled-in `boards/*.json` features and an admin-only
/// `verified.json` record that matches the exact `board_id` and `bios`.
pub fn effective_features(
    board_id: &str,
    bios: &str,
    local: Option<&VerifiedFeaturesFile>,
) -> Vec<Feature> {
    let mut out = compiled_features(board_id, bios);
    if let Some(rec) = local {
        if rec.version == 1
            && !board_id.is_empty()
            && !bios.is_empty()
            && rec.board_id.eq_ignore_ascii_case(board_id)
            && rec.bios_version == bios
        {
            out.extend(rec.features.iter().copied());
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn feature_allowed(
    board_id: &str,
    bios: &str,
    feature: Feature,
    local: Option<&VerifiedFeaturesFile>,
) -> bool {
    effective_features(board_id, bios, local).contains(&feature)
}

pub fn writes_allowed(board_id: &str, bios: &str) -> bool {
    !compiled_features(board_id, bios).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unverified_board_is_read_only() {
        assert!(super::find("8BD4").is_some());
        assert!(!super::writes_allowed("8BD4", "F.32"));
        assert!(!super::writes_allowed("FFFF", "F.32"));
        assert!(super::effective_features("8BD4", "F.32", None).is_empty());
    }

    #[test]
    fn local_verified_file_enables_only_verified_features_for_exact_bios() {
        let rec = VerifiedFeaturesFile {
            version: 1,
            board_id: "8BD4".into(),
            bios_version: "F.32".into(),
            verified_unix_ms: 1_700_000_000_000,
            features: vec![Feature::Fan, Feature::Thermal, Feature::Fan],
        };
        assert_eq!(
            effective_features("8BD4", "F.32", Some(&rec)),
            vec![Feature::Thermal, Feature::Fan]
        );
        assert!(feature_allowed("8BD4", "F.32", Feature::Fan, Some(&rec)));
        assert!(!feature_allowed("8BD4", "F.32", Feature::Mux, Some(&rec)));

        // BIOS update invalidates local verification immediately.
        assert!(effective_features("8BD4", "F.33", Some(&rec)).is_empty());
        assert!(!feature_allowed("8BD4", "F.33", Feature::Fan, Some(&rec)));

        // Different board invalidates local verification.
        assert!(effective_features("8C9C", "F.32", Some(&rec)).is_empty());
    }
}
