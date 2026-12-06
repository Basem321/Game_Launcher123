use super::common::{game, path_string};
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
                let exe = if install.is_empty() {
                    String::new()
                } else {
                    manifest
                        .launch_executable
                        .map(|exe| path_string(&PathBuf::from(&install).join(exe)))
                        .unwrap_or_default()
                };
                Some(game(
                    &name,
                    "Epic",
                    &format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"),
                    &install,
                    &exe,
                    "",
                    &format!("Epic_{app}"),
                ))
            })
            .collect()
    }
}
