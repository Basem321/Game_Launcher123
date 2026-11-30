//! Loads and persists protected service configuration, catalog, and profiles.

use crate::paths::{write_atomic_fsync, GuardPaths};
use radial_core::guard::{Catalog, GuardProfiles};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Service deployment configuration written by `installer/install.ps1`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    /// SID of the non-admin desktop user permitted to connect over IPC.
    #[serde(default)]
    pub allowed_user_sid: Option<String>,
    /// Normalized installation directory where authorized pipe clients must reside.
    #[serde(default = "default_install_dir")]
    pub install_dir: String,
}

fn default_install_dir() -> String {
    std::env::var("ProgramFiles")
        .map(|pf| PathBuf::from(pf).join("RadialGuard").to_string_lossy().into_owned())
        .unwrap_or_else(|_| r"C:\Program Files\RadialGuard".into())
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            allowed_user_sid: None,
            install_dir: default_install_dir(),
        }
    }
}

/// Loads `config.json`, falling back to defaults if not installed yet.
pub fn load_config(paths: &GuardPaths) -> ServiceConfig {
    fs::read_to_string(&paths.config_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Loads `catalog.json`, falling back to the built-in default catalog.
pub fn load_catalog(paths: &GuardPaths) -> Catalog {
    let catalog = fs::read_to_string(&paths.catalog_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(Catalog::default_builtin);
    sanitize_catalog(catalog)
}

fn sanitize_catalog(mut catalog: Catalog) -> Catalog {
    catalog.entries.retain(|entry| {
        !(entry.kind == radial_core::guard::CatalogEntryKind::Service
            && entry.target.eq_ignore_ascii_case("DoSvc"))
            && !(entry.kind == radial_core::guard::CatalogEntryKind::RegistryPolicy
                && entry.target.eq_ignore_ascii_case("DOMaxUploadBandwidth"))
    });
    catalog
}

/// Loads `profiles.json`, falling back to built-in default profiles.
/// Loads profile data and retains parse/read diagnostics for `status` output.
pub fn load_profiles_with_warnings(paths: &GuardPaths) -> (GuardProfiles, Vec<String>) {
    match fs::read_to_string(&paths.profiles_file) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(profiles) => (profiles, Vec::new()),
            Err(error) => (
                GuardProfiles::default(),
                vec![format!("profiles file ignored: invalid JSON/schema ({error})")],
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (GuardProfiles::default(), Vec::new())
        }
        Err(error) => (
            GuardProfiles::default(),
            vec![format!("profiles file ignored: read failed ({error})")],
        ),
    }
}

/// Atomically persists updated user overrides (`user_protected`, `user_throttles`) to `profiles.json`.
pub fn save_profiles(paths: &GuardPaths, profiles: &GuardProfiles) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(profiles)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_atomic_fsync(&paths.profiles_file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use radial_core::guard::{CatalogEntry, CatalogEntryKind};

    #[test]
    fn old_catalog_entries_for_dosvc_and_deprecated_upload_value_are_filtered() {
        let catalog = Catalog {
            schema: 1,
            entries: vec![
                CatalogEntry {
                    id: "svc:DoSvc".into(),
                    kind: CatalogEntryKind::Service,
                    target: "DoSvc".into(),
                    registry_key: None,
                    registry_value: None,
                    desired_dword: None,
                    default_kbps: None,
                },
                CatalogEntry {
                    id: "reg:DOMaxUploadBandwidth".into(),
                    kind: CatalogEntryKind::RegistryPolicy,
                    target: "DOMaxUploadBandwidth".into(),
                    registry_key: Some("SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization".into()),
                    registry_value: Some("DOMaxUploadBandwidth".into()),
                    desired_dword: Some(0),
                    default_kbps: None,
                },
            ],
        };
        let filtered = sanitize_catalog(catalog);
        assert!(filtered.entries.is_empty());
    }
}
