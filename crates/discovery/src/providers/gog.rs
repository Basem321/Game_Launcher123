use super::common::{contained_join, game, percent_encode};
use super::GameProvider;
use crate::registry::enum_subkeys;
use crate::registry::read_reg_string;
use radial_core::models::DetectedGame;
use std::path::Path;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const GOG_GAMES: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";

pub struct GogProvider;

impl GameProvider for GogProvider {
    fn name(&self) -> &'static str {
        "GOG"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        enum_subkeys(HKEY_LOCAL_MACHINE, GOG_GAMES)
            .into_iter()
            .filter_map(|id| {
                // BUG-067: GOG ids are numeric; non-numeric subkey names
                // are not games and must not reach the launch URI.
                id.parse::<u64>().ok()?;
                let key = format!("{GOG_GAMES}\\{id}");
                let name = read_reg_string(HKEY_LOCAL_MACHINE, &key, "GAMENAME")
                    .or_else(|| read_reg_string(HKEY_LOCAL_MACHINE, &key, "gameName"))?;
                let path = read_reg_string(HKEY_LOCAL_MACHINE, &key, "PATH")
                    .or_else(|| read_reg_string(HKEY_LOCAL_MACHINE, &key, "path"))
                    .unwrap_or_default();
                if !path.is_empty() && !Path::new(&path).is_dir() {
                    return None;
                }
                let exe = read_reg_string(HKEY_LOCAL_MACHINE, &key, "EXE")
                    .or_else(|| read_reg_string(HKEY_LOCAL_MACHINE, &key, "exe"))
                    .unwrap_or_default();
                let joined_exe = if exe.is_empty() {
                    String::new()
                } else if Path::new(&exe).is_absolute() {
                    exe.clone()
                } else {
                    // BUG-066: relative EXE must stay inside PATH.
                    contained_join(Path::new(&path), &exe)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                let launch = if joined_exe.is_empty() {
                    format!("goggalaxy://openGameView/{}", percent_encode(&id))
                } else {
                    joined_exe.clone()
                };
                let full_exe = joined_exe;
                Some(game(
                    &name,
                    "GOG",
                    &launch,
                    &path,
                    &full_exe,
                    "",
                    &format!("GOG_{id}"),
                ))
            })
            .collect()
    }
}
