//! Loads and persists protected service configuration, catalog, and profiles.

use crate::paths::{write_atomic_fsync, GuardPaths};
use radial_core::guard::{Catalog, CatalogEntryKind, GuardProfiles};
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

/// Loads `config.json`, retaining read/parse diagnostics when defaults are used.
pub fn load_config_with_warnings(paths: &GuardPaths) -> (ServiceConfig, Vec<String>) {
    match fs::read_to_string(&paths.config_file) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(config) => (config, Vec::new()),
            Err(error) => (
                ServiceConfig::default(),
                vec![format!("config file ignored: invalid JSON/schema ({error})")],
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (
            ServiceConfig::default(),
            vec![String::from("config file missing; using default deployment settings")],
        ),
        Err(error) => (
            ServiceConfig::default(),
            vec![format!("config file ignored: read failed ({error})")],
        ),
    }
}

/// Loads `catalog.json`, reporting when the built-in catalog replaces it.
pub fn load_catalog_with_warnings(paths: &GuardPaths) -> (Catalog, Vec<String>) {
    let (catalog, warnings) = match fs::read_to_string(&paths.catalog_file) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(catalog) => (catalog, Vec::new()),
            Err(error) => (
                Catalog::default_builtin(),
                vec![format!("catalog file ignored: invalid JSON/schema ({error})")],
            ),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (
            Catalog::default_builtin(),
            vec![String::from("catalog file missing; using built-in catalog")],
        ),
        Err(error) => (
            Catalog::default_builtin(),
            vec![format!("catalog file ignored: read failed ({error})")],
        ),
    };
    (sanitize_catalog(catalog), warnings)
}

fn sanitize_catalog(mut catalog: Catalog) -> Catalog {
    let builtin = Catalog::default_builtin();
    catalog.entries.retain(|entry| match entry.kind {
        // A tampered catalog must not turn the SYSTEM service into a generic
        // SCM/HKLM mutation primitive. Only allow the built-in targets.
        CatalogEntryKind::Service => {
            builtin
                .find(CatalogEntryKind::Service, &entry.target)
                .is_some()
        }
        CatalogEntryKind::RegistryPolicy => {
            entry.desired_dword.is_some()
                && builtin.registry_policies().any(|allowed| {
                    allowed
                        .registry_key
                        .as_deref()
                        .is_some_and(|key| {
                            entry
                                .registry_key
                                .as_deref()
                                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(key))
                        })
                        && allowed.registry_value.as_deref().is_some_and(|value| {
                            entry.registry_value.as_deref().is_some_and(|candidate| {
                                candidate.eq_ignore_ascii_case(value)
                            })
                        })
                })
        }
        _ => true,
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
    fn config_and_catalog_fallbacks_are_reported() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("guard-config-diagnostics-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let paths = GuardPaths::from_data_dir(dir.clone());
        fs::write(&paths.config_file, b"not json").unwrap();
        fs::write(&paths.catalog_file, b"not json").unwrap();

        let (_, config_warnings) = load_config_with_warnings(&paths);
        let (_, catalog_warnings) = load_catalog_with_warnings(&paths);
        assert!(config_warnings.iter().any(|w| w.contains("config file ignored")));
        assert!(catalog_warnings.iter().any(|w| w.contains("catalog file ignored")));

        fs::remove_dir_all(dir).unwrap();
    }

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

    #[test]
    fn catalog_keeps_only_builtin_service_and_registry_targets() {
        let builtin = Catalog::default_builtin();
        let mut entries = builtin.entries.clone();
        entries.push(CatalogEntry {
            id: "svc:WinDefend".into(),
            kind: CatalogEntryKind::Service,
            target: "WinDefend".into(),
            registry_key: None,
            registry_value: None,
            desired_dword: None,
            default_kbps: None,
        });
        entries.push(CatalogEntry {
            id: "reg:Run".into(),
            kind: CatalogEntryKind::RegistryPolicy,
            target: "Run".into(),
            registry_key: Some(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into()),
            registry_value: Some("Evil".into()),
            desired_dword: Some(1),
            default_kbps: None,
        });
        let filtered = sanitize_catalog(Catalog { schema: 1, entries });

        assert!(filtered.find(CatalogEntryKind::Service, "BITS").is_some());
        assert!(filtered.find(CatalogEntryKind::Service, "WinDefend").is_none());
        let registry: Vec<_> = filtered.registry_policies().collect();
        assert_eq!(registry.len(), 1);
        assert_eq!(
            registry[0].registry_value.as_deref(),
            Some("DODownloadMode")
        );
    }
}
