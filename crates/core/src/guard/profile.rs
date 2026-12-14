//! Guard profile definitions (`guard.json` schema from Master Plan 6.7).

use super::catalog::{Catalog, CatalogEntryKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Outbound bandwidth cap requested for a background process or launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThrottleSpec {
    pub exe: String,
    pub kbps: u32,
}

/// Raw profile block in `guard.json`, supporting single-parent inheritance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileConfig {
    #[serde(default)]
    pub inherits: Option<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub suspend_apps: Vec<String>,
    #[serde(default)]
    pub throttle_apps: Vec<ThrottleSpec>,
    /// `None` inherits from the parent profile (or the 30s default).
    #[serde(default)]
    pub restore_delay_s: Option<u32>,
    /// `None` inherits from the parent profile (or the 8s default).
    #[serde(default)]
    pub detect_delay_s: Option<u32>,
}

/// Concrete resolved profile after merging inherited base fields.
#[derive(Debug, Clone)]
pub struct ResolvedProfile {
    pub name: String,
    pub services: Vec<String>,
    pub suspend_apps: Vec<String>,
    pub throttle_apps: Vec<ThrottleSpec>,
    pub restore_delay_s: u32,
    pub detect_delay_s: u32,
}

/// Top-level `guard.json` container holding named profiles and user overrides.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardProfiles {
    pub profiles: BTreeMap<String, ProfileConfig>,
    #[serde(default)]
    pub user_protected: Vec<String>,
    #[serde(default)]
    pub user_throttles: Vec<ThrottleSpec>,
}

impl Default for GuardProfiles {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert(
            "balanced".into(),
            ProfileConfig {
                inherits: None,
                services: vec!["BITS".into(), "UsoSvc".into(), "wuauserv".into()],
                suspend_apps: vec!["OneDrive.exe".into(), "Dropbox.exe".into()],
                throttle_apps: vec![ThrottleSpec {
                    exe: "steamwebhelper.exe".into(),
                    kbps: 256,
                }],
                restore_delay_s: Some(30),
                detect_delay_s: Some(8),
            },
        );
        profiles.insert(
            "aggressive".into(),
            ProfileConfig {
                inherits: Some("balanced".into()),
                services: vec![
                    "BITS".into(),
                    "UsoSvc".into(),
                    "wuauserv".into(),
                    "InstallService".into(),
                ],
                suspend_apps: Vec::new(),
                throttle_apps: Vec::new(),
                restore_delay_s: Some(30),
                detect_delay_s: Some(8),
            },
        );
        Self {
            profiles,
            user_protected: Vec::new(),
            user_throttles: Vec::new(),
        }
    }
}

impl GuardProfiles {
    /// Lists profile targets that fail the allowlist/catalog validation gate.
    pub fn validate_catalog(&self, catalog: &Catalog) -> Vec<String> {
        let mut warnings = Vec::new();
        for (profile_name, profile) in &self.profiles {
            if let Some(parent) = &profile.inherits {
                if parent == profile_name || !self.profiles.contains_key(parent) {
                    warnings.push(format!(
                        "profile '{profile_name}' ignored inheritance '{parent}': missing or cyclic parent"
                    ));
                }
            }
            for service in &profile.services {
                if catalog.find(CatalogEntryKind::Service, service).is_none() {
                    warnings.push(format!(
                        "profile '{profile_name}' service '{service}' ignored: not in catalog"
                    ));
                }
            }
            for app in &profile.suspend_apps {
                if catalog.find(CatalogEntryKind::SuspendApp, app).is_none() {
                    warnings.push(format!(
                        "profile '{profile_name}' suspend app '{app}' ignored: not in catalog"
                    ));
                }
            }
            for throttle in &profile.throttle_apps {
                if catalog
                    .find(CatalogEntryKind::ThrottleApp, &throttle.exe)
                    .is_none()
                {
                    warnings.push(format!(
                        "profile '{profile_name}' throttle app '{}' ignored: not in catalog",
                        throttle.exe
                    ));
                }
            }
        }
        warnings
    }

    /// Resolves a profile by name, applying transitive inheritance
    /// safely without cycles (BUG-032). Ancestors contribute first;
    /// descendants override throttle entries by exe name. Delays take
    /// the closest defined value and are clamped to [0, 3600] seconds.
    pub fn resolve(&self, name: &str) -> Option<ResolvedProfile> {
        // Walk child -> ancestors with a visited-name set.
        let mut chain: Vec<&ProfileConfig> = Vec::new();
        let mut visited: Vec<&str> = Vec::new();
        let mut current_name = name;
        let mut current = self.profiles.get(name)?;
        loop {
            if visited.contains(&current_name) {
                break;
            }
            visited.push(current_name);
            chain.push(current);
            let Some(parent_name) = &current.inherits else {
                break;
            };
            if parent_name == current_name || visited.contains(&parent_name.as_str()) {
                break;
            }
            match self.profiles.get(parent_name) {
                Some(parent) => {
                    current = parent;
                    current_name = parent_name.as_str();
                }
                None => break,
            }
        }

        let mut services: Vec<String> = Vec::new();
        let mut suspend_apps: Vec<String> = Vec::new();
        let mut throttle_apps: Vec<ThrottleSpec> = Vec::new();
        // Root ancestor first so descendants override by exe.
        for cfg in chain.iter().rev() {
            for s in &cfg.services {
                if !services.iter().any(|x| x.eq_ignore_ascii_case(s)) {
                    services.push(s.clone());
                }
            }
            for a in &cfg.suspend_apps {
                if !suspend_apps.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                    suspend_apps.push(a.clone());
                }
            }
            for t in &cfg.throttle_apps {
                if let Some(pos) = throttle_apps
                    .iter()
                    .position(|x| x.exe.eq_ignore_ascii_case(&t.exe))
                {
                    throttle_apps[pos] = t.clone();
                } else {
                    throttle_apps.push(t.clone());
                }
            }
        }

        let restore_delay_s = chain
            .iter()
            .find_map(|c| c.restore_delay_s)
            .unwrap_or(30)
            .clamp(0, 3600);
        let detect_delay_s = chain
            .iter()
            .find_map(|c| c.detect_delay_s)
            .unwrap_or(8)
            .clamp(0, 3600);

        Some(ResolvedProfile {
            name: name.into(),
            services,
            suspend_apps,
            throttle_apps,
            restore_delay_s,
            detect_delay_s,
        })
    }
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
