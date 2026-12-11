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
    /// Internet RTT probe target. Installer-configurable; defaults to 1.1.1.1.
    #[serde(default)]
    pub ping_target: Option<String>,
    /// Optional game endpoint RTT target (diagnostics only).
    #[serde(default)]
    pub game_ping_target: Option<String>,
}

fn default_install_dir() -> String {
    std::env::var("ProgramFiles")
        .map(|pf| {
            PathBuf::from(pf)
                .join("RadialGuard")
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|_| r"C:\Program Files\RadialGuard".into())
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            allowed_user_sid: None,
            install_dir: default_install_dir(),
            ping_target: None,
            game_ping_target: None,
        }
    }
}

/// Parses a dotted IPv4 address. Anything else is rejected (no DNS resolution).
pub fn parse_ipv4(raw: &str) -> Option<[u8; 4]> {
    let mut octets = [0u8; 4];
    let mut parts = raw.trim().split('.');
    for octet in &mut octets {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *octet = part.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(octets)
}

impl ServiceConfig {
    /// Internet probe target, falling back to 1.1.1.1 when unset or invalid.
    pub fn ping_target_v4(&self) -> [u8; 4] {
        self.ping_target
            .as_deref()
            .and_then(parse_ipv4)
            .unwrap_or([1, 1, 1, 1])
    }

    /// Optional game endpoint probe; invalid values are ignored.
    pub fn game_ping_target_v4(&self) -> Option<[u8; 4]> {
        self.game_ping_target.as_deref().and_then(parse_ipv4)
    }
}

/// Loads `config.json`, retaining read/parse diagnostics when defaults are used.
pub fn load_config_with_warnings(paths: &GuardPaths) -> (ServiceConfig, Vec<String>) {
    let (mut config, mut warnings): (ServiceConfig, Vec<String>) =
        match fs::read_to_string(&paths.config_file) {
            Ok(raw) => match serde_json::from_str(&raw) {
                Ok(config) => (config, Vec::new()),
                Err(error) => (
                    ServiceConfig::default(),
                    vec![format!(
                        "config file ignored: invalid JSON/schema ({error})"
                    )],
                ),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (
                ServiceConfig::default(),
                vec![String::from(
                    "config file missing; using default deployment settings",
                )],
            ),
            Err(error) => (
                ServiceConfig::default(),
                vec![format!("config file ignored: read failed ({error})")],
            ),
        };
    if config
        .allowed_user_sid
        .as_deref()
        .is_none_or(|sid| sid.trim().is_empty())
    {
        warnings.push(String::from(
            "pipe ACL restricted to SYSTEM and Administrators only (allowed_user_sid missing)",
        ));
    }
    if config
        .ping_target
        .as_deref()
        .is_some_and(|target| parse_ipv4(target).is_none())
    {
        warnings.push(String::from(
            "ping_target ignored: not an IPv4 address; using 1.1.1.1",
        ));
    }
    if config
        .game_ping_target
        .as_deref()
        .is_some_and(|target| parse_ipv4(target).is_none())
    {
        warnings.push(String::from(
            "game_ping_target ignored: not an IPv4 address",
        ));
    }
    // BUG-012: an explicitly empty/root `install_dir` would make the
    // client-exe prefix check match every path (`/` prefix). The serde
    // default only fires when the field is absent, so validate content.
    if !is_usable_install_dir(&config.install_dir) {
        warnings.push(format!(
            "install_dir {:?} is empty or a filesystem root; using default install directory",
            config.install_dir
        ));
        config.install_dir = default_install_dir();
    }
    (config, warnings)
}

/// An install dir must name a directory below a drive/UNC root, never
/// the root itself (prefix-matching the root admits every client exe).
fn is_usable_install_dir(raw: &str) -> bool {
    let normalized = raw
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    // Drive root ("c:") or bare "/" are not usable install directories.
    if normalized == "/" || normalized.len() == 2 && normalized.ends_with(':') {
        return false;
    }
    true
}

/// Loads `catalog.json`, reporting when the built-in catalog replaces it.
pub fn load_catalog_with_warnings(paths: &GuardPaths) -> (Catalog, Vec<String>) {
    let (catalog, warnings) = match fs::read_to_string(&paths.catalog_file) {
        Ok(raw) => match serde_json::from_str(&raw) {
            Ok(catalog) => (catalog, Vec::new()),
            Err(error) => (
                Catalog::default_builtin(),
                vec![format!(
                    "catalog file ignored: invalid JSON/schema ({error})"
                )],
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
        CatalogEntryKind::Service => builtin
            .find(CatalogEntryKind::Service, &entry.target)
            .is_some(),
        CatalogEntryKind::RegistryPolicy => {
            entry.desired_dword.is_some()
                && builtin.registry_policies().any(|allowed| {
                    allowed.desired_dword == entry.desired_dword
                        && allowed.registry_key.as_deref().is_some_and(|key| {
                            entry
                                .registry_key
                                .as_deref()
                                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(key))
                        })
                        && allowed.registry_value.as_deref().is_some_and(|value| {
                            entry
                                .registry_value
                                .as_deref()
                                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(value))
                        })
                })
        }
        _ => true,
    });
    catalog
}

/// Loads `profiles.json`, falling back to `profiles.json.bak` if the primary is corrupt.
/// Returns `(profiles, warnings, unreadable)` where `unreadable = true` forces fail-closed
/// rejection of `GameStarted` when an existing `profiles.json` cannot be read or recovered.
pub fn load_profiles_with_warnings(paths: &GuardPaths) -> (GuardProfiles, Vec<String>, bool) {
    let err_msg = match fs::read_to_string(&paths.profiles_file) {
        Ok(raw) => match serde_json::from_str::<GuardProfiles>(&raw) {
            Ok(profiles) => {
                let backup = paths.profiles_file.with_extension("json.bak");
                if !backup.exists() {
                    let _ = write_atomic_fsync(&backup, raw.as_bytes());
                }
                return (profiles, Vec::new(), false);
            }
            Err(error) => format!("invalid JSON/schema ({error})"),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (GuardProfiles::default(), Vec::new(), false);
        }
        Err(error) => format!("read failed ({error})"),
    };

    let backup = paths.profiles_file.with_extension("json.bak");
    if let Ok(bak_raw) = fs::read_to_string(&backup) {
        if let Ok(profiles) = serde_json::from_str::<GuardProfiles>(&bak_raw) {
            return (
                profiles,
                vec![format!(
                    "profiles.json unreadable ({err_msg}); restored from profiles.json.bak"
                )],
                false,
            );
        }
    }

    (
        GuardProfiles::default(),
        vec![format!(
            "PROFILES_UNREADABLE: profiles.json {err_msg} and no valid backup"
        )],
        true,
    )
}

/// Atomically persists updated user overrides (`user_protected`, `user_throttles`) to `profiles.json`,
/// preserving the previous valid file in `profiles.json.bak`.
pub fn save_profiles(paths: &GuardPaths, profiles: &GuardProfiles) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(profiles)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let backup = paths.profiles_file.with_extension("json.bak");
    if paths.profiles_file.exists() {
        if let Ok(prev) = fs::read(&paths.profiles_file) {
            if serde_json::from_slice::<GuardProfiles>(&prev).is_ok() {
                write_atomic_fsync(&backup, &prev)?;
            }
        }
    } else {
        write_atomic_fsync(&backup, &bytes)?;
    }
    write_atomic_fsync(&paths.profiles_file, &bytes)
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
