use super::GameProvider;
use radial_core::models::DetectedGame;
use std::path::PathBuf;

pub struct ManualProvider;

impl GameProvider for ManualProvider {
    fn name(&self) -> &'static str {
        "Manual"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        let Some(dir) = std::env::var_os("RADIAL_LAUNCHER_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .map(|base| base.join("RadialLauncher"))
            })
        else {
            return Vec::new();
        };
        let path = dir.join("games.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
}
