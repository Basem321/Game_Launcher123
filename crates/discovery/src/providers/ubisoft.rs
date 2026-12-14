use super::common::{game, percent_encode};
use super::GameProvider;
use crate::registry::{enum_subkeys, read_reg_string};
use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const INSTALLS: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";

pub struct UbisoftProvider;

impl GameProvider for UbisoftProvider {
    fn name(&self) -> &'static str {
        "Ubisoft"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let mut games = Vec::new();
        for id in enum_subkeys(HKEY_LOCAL_MACHINE, INSTALLS) {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            let key = format!("{INSTALLS}\\{id}");
            let Some(install) = read_reg_string(HKEY_LOCAL_MACHINE, &key, "InstallDir") else {
                continue;
            };
            if !std::path::Path::new(&install).is_dir() {
                continue;
            }
            let Some(name) = std::path::Path::new(&install)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
            else {
                continue;
            };
            games.push(game(
                &name,
                "Ubisoft",
                &format!("uplay://launch/{}/0", percent_encode(&id)),
                &install,
                "",
                "",
                &format!("Ubisoft_{id}"),
            ));
        }
        games
    }
}
