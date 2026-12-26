//! Read-only provider implementations; these never launch applications or mutate manifests.

mod battlenet;
mod common;
mod ea;
mod epic;
mod exe_info;
mod folder_scan;
mod gog;
mod lnk;
mod manual;
mod registry_provider;
mod steam;
mod ubisoft;
mod xbox;

use radial_core::models::DetectedGame;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) fn folder_scan_in_roots(
    desktops: &[PathBuf],
    containers: &[PathBuf],
    cancel: &AtomicBool,
) -> Vec<DetectedGame> {
    folder_scan::FolderScanProvider::discover_in_roots(desktops, containers, cancel)
}

pub trait GameProvider: Send {
    fn name(&self) -> &'static str;
    fn discover(&self) -> Vec<DetectedGame>;
    /// Cooperative cancellation (BUG-070): providers check `cancel`
    /// between items of work and return their partial results when
    /// it fires, so a timed-out scan stops starting new expensive
    /// work. The default refuses to start at all when already
    /// cancelled; every built-in provider overrides this with
    /// per-item checks.
    ///
    /// Honest limit: a single synchronous OS call (registry
    /// enumeration, `read_dir` on a dead share, Shell link
    /// resolution) cannot be interrupted once started. Those cases
    /// stay bounded by the persistent worker manager — one worker
    /// per provider, marked busy until the call returns — never by
    /// spawning replacement threads.
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        self.discover()
    }
}

pub use steam::steam_library_roots;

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
