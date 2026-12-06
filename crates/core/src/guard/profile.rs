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

    /// Resolves a profile by name, applying one-level inheritance safely without cycles.
    pub fn resolve(&self, name: &str) -> Option<ResolvedProfile> {
        let cfg = self.profiles.get(name)?;
        let mut services = Vec::new();
        let mut suspend_apps = Vec::new();
        let mut throttle_apps = Vec::new();
        let mut restore_delay_s = cfg.restore_delay_s;
        let mut detect_delay_s = cfg.detect_delay_s;

        if let Some(parent_name) = &cfg.inherits {
            if parent_name != name {
                if let Some(parent) = self.profiles.get(parent_name) {
                    services.extend(parent.services.iter().cloned());
                    suspend_apps.extend(parent.suspend_apps.iter().cloned());
                    throttle_apps.extend(parent.throttle_apps.iter().cloned());
                    if restore_delay_s.is_none() {
                        restore_delay_s = parent.restore_delay_s;
                    }
                    if detect_delay_s.is_none() {
                        detect_delay_s = parent.detect_delay_s;
                    }
                }
            }
        }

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

        Some(ResolvedProfile {
            name: name.into(),
            services,
            suspend_apps,
            throttle_apps,
            restore_delay_s: restore_delay_s.unwrap_or(30),
            detect_delay_s: detect_delay_s.unwrap_or(8),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggressive_inherits_balanced_apps_and_adds_install_service() {
        let profiles = GuardProfiles::default();
        let resolved = profiles.resolve("aggressive").expect("aggressive exists");
        assert!(resolved.services.iter().any(|s| s == "InstallService"));
        assert!(!resolved
            .services
            .iter()
            .any(|s| s.eq_ignore_ascii_case("DoSvc")));
        assert!(resolved.suspend_apps.iter().any(|a| a == "OneDrive.exe"));
        assert!(resolved
            .throttle_apps
            .iter()
            .any(|t| t.exe == "steamwebhelper.exe" && t.kbps == 256));
    }

    #[test]
    fn child_profile_can_explicitly_override_default_valued_delays() {
        let mut profiles = GuardProfiles::default();
        profiles
            .profiles
            .get_mut("balanced")
            .unwrap()
            .restore_delay_s = Some(12);
        profiles
            .profiles
            .get_mut("balanced")
            .unwrap()
            .detect_delay_s = Some(3);
        profiles.profiles.insert(
            "explicit".into(),
            ProfileConfig {
                inherits: Some("balanced".into()),
                restore_delay_s: Some(30),
                detect_delay_s: Some(8),
                ..Default::default()
            },
        );
        let resolved = profiles.resolve("explicit").expect("explicit exists");
        assert_eq!(resolved.restore_delay_s, 30);
        assert_eq!(resolved.detect_delay_s, 8);

        profiles.profiles.insert(
            "inherited".into(),
            ProfileConfig {
                inherits: Some("balanced".into()),
                ..Default::default()
            },
        );
        let inherited = profiles.resolve("inherited").expect("inherited exists");
        assert_eq!(inherited.restore_delay_s, 12);
        assert_eq!(inherited.detect_delay_s, 3);
    }

    #[test]
    fn catalog_validation_reports_non_catalog_targets() {
        let mut profiles = GuardProfiles::default();
        profiles
            .profiles
            .get_mut("balanced")
            .unwrap()
            .services
            .push("DoSvc".into());
        let warnings = profiles.validate_catalog(&Catalog::default_builtin());
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("DoSvc") && warning.contains("not in catalog")));
    }
}
