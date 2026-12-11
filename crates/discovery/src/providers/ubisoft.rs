use super::common::{game, percent_encode};
use super::GameProvider;
use crate::registry::{enum_subkeys, read_reg_string};
use radial_core::models::DetectedGame;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const INSTALLS: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";

pub struct UbisoftProvider;

impl GameProvider for UbisoftProvider {
    fn name(&self) -> &'static str {
        "Ubisoft"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        enum_subkeys(HKEY_LOCAL_MACHINE, INSTALLS)
            .into_iter()
            .filter_map(|id| {
                let key = format!("{INSTALLS}\\{id}");
                let install = read_reg_string(HKEY_LOCAL_MACHINE, &key, "InstallDir")?;
                if !std::path::Path::new(&install).is_dir() {
                    return None;
                }
                let name = std::path::Path::new(&install)
                    .file_name()?
                    .to_string_lossy();
                Some(game(
                    &name,
                    "Ubisoft",
                    &format!("uplay://launch/{}/0", percent_encode(&id)),
                    &install,
                    "",
                    "",
                    &format!("Ubisoft_{id}"),
                ))
            })
            .collect()
    }
}
