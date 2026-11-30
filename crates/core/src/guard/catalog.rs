//! Allowlist catalog of targets Game Guard is permitted to act upon.

use serde::{Deserialize, Serialize};

/// Category and permitted action for a catalog entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogEntryKind {
    Service,
    RegistryPolicy,
    SuspendApp,
    ThrottleApp,
}

/// Single allowlisted target in `catalog.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub kind: CatalogEntryKind,
    pub target: String,
    #[serde(default)]
    pub registry_key: Option<String>,
    #[serde(default)]
    pub registry_value: Option<String>,
    #[serde(default)]
    pub desired_dword: Option<u32>,
    #[serde(default)]
    pub default_kbps: Option<u32>,
}

/// Complete allowlist loaded from `%ProgramData%\RadialGuard\catalog.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    pub entries: Vec<CatalogEntry>,
}

impl Catalog {
    /// Returns the built-in default catalog matching Master Plan Section 6.2.
    pub fn default_builtin() -> Self {
        let mut entries = Vec::new();
        for svc in ["BITS", "wuauserv", "UsoSvc", "InstallService"] {
            entries.push(CatalogEntry {
                id: format!("svc:{svc}"),
                kind: CatalogEntryKind::Service,
                target: svc.into(),
                registry_key: None,
                registry_value: None,
                desired_dword: None,
                default_kbps: None,
            });
        }
        let do_key = r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
        for val in ["DODownloadMode"] {
            entries.push(CatalogEntry {
                id: format!("reg:{val}"),
                kind: CatalogEntryKind::RegistryPolicy,
                target: val.into(),
                registry_key: Some(do_key.into()),
                registry_value: Some(val.into()),
                desired_dword: Some(0),
                default_kbps: None,
            });
        }
        for app in [
            "OneDrive.exe",
            "Dropbox.exe",
            "GoogleDriveFS.exe",
            "MicrosoftEdgeUpdate.exe",
            "GoogleUpdate.exe",
            "AdobeUpdateService.exe",
            "CCXProcess.exe",
        ] {
            entries.push(CatalogEntry {
                id: format!("suspend:{app}"),
                kind: CatalogEntryKind::SuspendApp,
                target: app.into(),
                registry_key: None,
                registry_value: None,
                desired_dword: None,
                default_kbps: None,
            });
        }
        for launcher in [
            "steam.exe",
            "steamwebhelper.exe",
            "EpicGamesLauncher.exe",
            "EpicWebHelper.exe",
            "EADesktop.exe",
            "EABackgroundService.exe",
            "upc.exe",
            "UbisoftConnect.exe",
            "Battle.net.exe",
            "RiotClientServices.exe",
        ] {
            entries.push(CatalogEntry {
                id: format!("throttle:{launcher}"),
                kind: CatalogEntryKind::ThrottleApp,
                target: launcher.into(),
                registry_key: None,
                registry_value: None,
                desired_dword: None,
                default_kbps: Some(256),
            });
        }
        Self { schema: 1, entries }
    }

    /// Finds a catalog entry matching `kind` and case-insensitive `target` (with/without `.exe`).
    pub fn find(&self, kind: CatalogEntryKind, target: &str) -> Option<&CatalogEntry> {
        let want = super::protected::ProtectedList::normalize_name(target);
        self.entries
            .iter()
            .find(|e| e.kind == kind && super::protected::ProtectedList::normalize_name(&e.target) == want)
    }

    /// Returns all registry policy entries defined in the catalog.
    pub fn registry_policies(&self) -> impl Iterator<Item = &CatalogEntry> {
        self.entries
            .iter()
            .filter(|e| e.kind == CatalogEntryKind::RegistryPolicy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_catalog_excludes_dosvc_scm_and_deprecated_upload_value() {
        let catalog = Catalog::default_builtin();
        assert!(catalog.find(CatalogEntryKind::Service, "DoSvc").is_none());
        assert!(catalog
            .find(CatalogEntryKind::RegistryPolicy, "DOMaxUploadBandwidth")
            .is_none());
    }
}
