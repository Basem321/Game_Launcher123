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
    fs::read_to_string(&paths.catalog_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(Catalog::default_builtin)
}

/// Loads `profiles.json`, falling back to built-in default profiles.
pub fn load_profiles(paths: &GuardPaths) -> GuardProfiles {
    fs::read_to_string(&paths.profiles_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Atomically persists updated user overrides (`user_protected`, `user_throttles`) to `profiles.json`.
pub fn save_profiles(paths: &GuardPaths, profiles: &GuardProfiles) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(profiles)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_atomic_fsync(&paths.profiles_file, &bytes)
}
