//! Rust game discovery primitives for the Rust launcher.

pub mod dedup;
pub(crate) mod evidence;
pub mod library_cache;
pub mod providers;
pub mod registry;
pub mod scan_service;
pub mod worker_manager;

use radial_core::models::DetectedGame;

pub fn discover_all() -> Vec<Vec<DetectedGame>> {
    providers::default_providers()
        .into_iter()
        .map(|provider| provider.discover())
        .collect()
}

pub fn discover_and_deduplicate() -> Vec<DetectedGame> {
    dedup::merge_and_dedup(&discover_all())
}

pub fn discover_and_deduplicate_with_diagnostics() -> (Vec<DetectedGame>, Vec<String>) {
    dedup::merge_and_dedup_with_diagnostics(&discover_all())
}
