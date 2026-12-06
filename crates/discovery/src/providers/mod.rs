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

pub trait GameProvider: Send {
    fn name(&self) -> &'static str;
    fn discover(&self) -> Vec<DetectedGame>;
}

pub fn default_providers() -> Vec<Box<dyn GameProvider>> {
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
    fn providers_follow_csharp_priority_order() {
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
