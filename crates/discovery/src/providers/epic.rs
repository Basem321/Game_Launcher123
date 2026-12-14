use super::common::{contained_join, game, path_string, percent_encode};
use super::GameProvider;
use radial_core::models::DetectedGame;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct EpicProvider;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    display_name: Option<String>,
    install_location: Option<String>,
    app_name: Option<String>,
    launch_executable: Option<String>,
}

impl GameProvider for EpicProvider {
    fn name(&self) -> &'static str {
        "Epic"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let Some(program_data) = std::env::var_os("ProgramData").map(PathBuf::from) else {
            return Vec::new();
        };
        let manifests = program_data
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        let mut games = Vec::new();
        let Ok(entries) = std::fs::read_dir(manifests) else {
            return games;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
            {
                continue;
            }
            let Ok(json) = std::fs::read_to_string(path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<Manifest>(&json) else {
                continue;
            };
            let (Some(name), Some(app)) = (manifest.display_name, manifest.app_name) else {
                continue;
            };
            let install = manifest.install_location.unwrap_or_default();
            // BUG-067: stale manifests whose install dir is gone are
            // phantom entries — skip them.
            if !install.is_empty() && !PathBuf::from(&install).is_dir() {
                continue;
            }
            let exe = if install.is_empty() {
                String::new()
            } else {
                // BUG-066: launch_executable must stay inside install.
                manifest
                    .launch_executable
                    .as_deref()
                    .and_then(|exe| contained_join(&PathBuf::from(&install), exe))
                    .map(|p| path_string(&p))
                    .unwrap_or_default()
            };
            games.push(game(
                &name,
                "Epic",
                &format!(
                    "com.epicgames.launcher://apps/{}?action=launch&silent=true",
                    percent_encode(&app)
                ),
                &install,
                &exe,
                "",
                &format!("Epic_{app}"),
            ));
        }
        games
    }
}
