use super::common::{contained_join, game, path_string, percent_encode};
use super::GameProvider;
use radial_core::models::DetectedGame;
use serde::Deserialize;
use std::path::PathBuf;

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
        let Some(program_data) = std::env::var_os("ProgramData").map(PathBuf::from) else {
            return Vec::new();
        };
        let manifests = program_data
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        std::fs::read_dir(manifests)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("item"))
            })
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .filter_map(|json| serde_json::from_str::<Manifest>(&json).ok())
            .filter_map(|manifest| {
                let (name, app) = (manifest.display_name?, manifest.app_name?);
                let install = manifest.install_location.unwrap_or_default();
                // BUG-067: stale manifests whose install dir is gone are
                // phantom entries — skip them.
                if !install.is_empty() && !PathBuf::from(&install).is_dir() {
                    return None;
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
                Some(game(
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
                ))
            })
            .collect()
    }
}
