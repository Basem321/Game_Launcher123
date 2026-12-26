use super::common::{
    game, is_own_launcher_path, is_publisher_stub_exe, is_publisher_stub_name, path_string,
    registry_entry_is_stub, top_level_exe,
};
use super::GameProvider;
use crate::evidence::paths_have_game_evidence;
use crate::registry::{enum_subkeys, read_reg_dword, read_reg_string};
use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

#[path = "registry_provider_support.rs"]
mod support;

use support::{in_package_cache, is_system_component, parse_display_icon};

const HKLM_UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const HKLM_WOW_UNINSTALL: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
const HKCU_UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub struct RegistryProvider;

impl GameProvider for RegistryProvider {
    fn name(&self) -> &'static str {
        "Registry"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let roots = [
            (HKEY_LOCAL_MACHINE, HKLM_UNINSTALL),
            (HKEY_LOCAL_MACHINE, HKLM_WOW_UNINSTALL),
            (HKEY_CURRENT_USER, HKCU_UNINSTALL),
        ];
        let mut games = Vec::new();
        let mut seen = Vec::new();
        for (root, path) in roots {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            // enum_subkeys is one synchronous enumeration; cancel
            // is checked between per-subkey registry reads below.
            for subkey in enum_subkeys(root, path) {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                let full = format!("{path}\\{subkey}");
                if is_system_component(read_reg_dword(root, &full, "SystemComponent")) {
                    continue;
                }
                let Some(name) = read_reg_string(root, &full, "DisplayName")
                    .filter(|name| !name.trim().is_empty())
                else {
                    continue;
                };
                if is_publisher_stub_name(&name) {
                    continue;
                }
                let install = read_reg_string(root, &full, "InstallLocation").unwrap_or_default();
                let icon = read_reg_string(root, &full, "DisplayIcon").unwrap_or_default();
                // Installer caches under %ProgramData%\Package Cache hold
                // redistributable payloads (e.g. GameSDK.exe), never games.
                if in_package_cache(&install) || in_package_cache(&icon) {
                    continue;
                }
                let icon_path = parse_display_icon(&icon);
                let icon_is_stub = !icon_path.is_empty()
                    && is_publisher_stub_exe(std::path::Path::new(&icon_path));
                let exe = if !icon_is_stub
                    && icon_path.to_ascii_lowercase().ends_with(".exe")
                    && std::path::Path::new(&icon_path).is_file()
                {
                    icon_path.to_owned()
                } else {
                    top_level_exe(std::path::Path::new(&install))
                        .map(|path| path_string(&path))
                        .unwrap_or_default()
                };
                if exe.is_empty() || registry_entry_is_stub(&name, &exe) {
                    continue;
                }
                if is_own_launcher_path(&name, &install, &exe, &exe)
                    || radial_core::naming::is_excluded_non_game_app(&name, &exe, &install)
                {
                    continue;
                }
                let exe_name = std::path::Path::new(&exe)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                if [
                    "unins",
                    "uninstall",
                    "crashhandler",
                    "crash_report",
                    "installer",
                ]
                .iter()
                .any(|part| exe_name.contains(part))
                {
                    continue;
                }
                let install = if install.is_empty() {
                    std::path::Path::new(&exe)
                        .parent()
                        .map(path_string)
                        .unwrap_or_default()
                } else {
                    install
                };
                // Dynamic verification: an uninstall entry is only a game
                // when the registered install/exe tree carries positive game
                // evidence (engine, SDK, game data archives, game layout).
                // Publisher/name heuristics and static app lists are not used.
                if !paths_have_game_evidence(
                    std::path::Path::new(&install),
                    std::path::Path::new(&exe),
                ) {
                    continue;
                }
                let uid = format!("Reg_{}", NameNormalizer::normalize(&name));
                if seen
                    .iter()
                    .any(|value: &String| value.eq_ignore_ascii_case(&uid))
                {
                    continue;
                }
                seen.push(uid.clone());
                let mut found = game(&name, "Registry", &exe, &install, &exe, "", &uid);
                found.raw_name = Some(name);
                games.push(found);
            }
        }
        games
    }
}

#[cfg(test)]
#[path = "registry_provider_tests.rs"]
mod tests;
