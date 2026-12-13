//! Read-only provider implementations; these never launch applications or mutate manifests.

mod battlenet;
mod common;
mod ea;
mod epic;
mod folder_scan;
mod gog;
mod lnk;
mod manual;
mod registry_provider;
mod steam;
mod ubisoft;
mod xbox;

use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, Ordering};

pub trait GameProvider: Send {
    fn name(&self) -> &'static str;
    fn discover(&self) -> Vec<DetectedGame>;
    /// Cooperative cancellation (BUG-070): providers with long loops
    /// override to abort promptly when the scan timeout fires, instead
    /// of leaving zombie threads running detached forever.
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let _ = cancel.load(Ordering::Relaxed);
        self.discover()
    }
}

pub fn default_providers() -> Vec<Box<dyn GameProvider + Send>> {
    vec![
        Box::new(steam::SteamProvider),
        Box::new(epic::EpicProvider),
        Box::new(gog::GogProvider),
        Box::new(xbox::XboxProvider),
        Box::new(ea::EaProvider),
        Box::new(ubisoft::UbisoftProvider),
        Box::new(battlenet::BattleNetProvider),
        Box::new(registry_provider::RegistryProvider),
        Box::new(folder_scan::FolderScanProvider),
        Box::new(manual::ManualProvider),
    ]
}

#[cfg(test)]
mod tests {
    use super::default_providers;

    #[test]
    fn providers_follow_priority_order() {
        let names: Vec<_> = default_providers()
            .iter()
            .map(|provider| provider.name())
            .collect();
        assert_eq!(
            names,
            [
                "Steam",
                "Epic",
                "GOG",
                "Xbox",
                "EA",
                "Ubisoft",
                "Battle.net",
                "Registry",
                "FolderScan",
                "Manual"
            ]
        );
    }
}
