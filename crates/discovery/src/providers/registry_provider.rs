use super::common::{game, path_string, top_level_exe};
use super::GameProvider;
use crate::registry::{enum_subkeys, read_reg_string};
use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const HKLM_UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const HKLM_WOW_UNINSTALL: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
const HKCU_UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const PUBLISHERS: &[&str] = &[
    "Electronic Arts", "EA", "Ubisoft", "Bethesda", "CD Projekt", "Rockstar Games", "2K",
    "Activision", "Blizzard", "Capcom", "Bandai Namco", "Square Enix", "SEGA", "Warner Bros",
    "Sony Interactive", "PlayStation", "Xbox Game Studios", "Microsoft Studios", "Epic Games",
    "Riot Games", "Valve", "FromSoftware", "GOG", "Paradox", "Techland", "Remedy", "Focus Home",
    "Focus Entertainment", "Deep Silver", "THQ Nordic", "Krafton", "miHoYo", "HoYoverse", "Mojang",
    "Devolver Digital", "Koei Tecmo", "Konami", "IO Interactive", "Bungie", "Crytek", "Gearbox",
    "Obsidian", "Respawn", "BioWare", "Naughty Dog", "Insomniac", "Santa Monica", "Lucasfilm",
    "LucasArts", "THQ", "Atari", "Telltale",
];

pub struct RegistryProvider;

impl GameProvider for RegistryProvider {
    fn name(&self) -> &'static str { "Registry" }
    fn discover(&self) -> Vec<DetectedGame> {
        let roots = [
            (HKEY_LOCAL_MACHINE, HKLM_UNINSTALL),
            (HKEY_LOCAL_MACHINE, HKLM_WOW_UNINSTALL),
            (HKEY_CURRENT_USER, HKCU_UNINSTALL),
        ];
        let mut games = Vec::new();
        let mut seen = Vec::new();
        for (root, path) in roots {
            for subkey in enum_subkeys(root, path) {
                let full = format!("{path}\\{subkey}");
                let Some(name) = read_reg_string(root, &full, "DisplayName").filter(|name| !name.trim().is_empty()) else { continue };
                if ["Steam", "Riot Client", "Epic Games Launcher", "Battle.net", "EA Desktop", "Ubisoft Connect", "GOG GALAXY"]
                    .iter().any(|skip| name.trim().eq_ignore_ascii_case(skip)) { continue; }
                if ["Driver", "Runtime", "Redistributable", "Visual C++", "DirectX", ".NET", "SDK", "Update for", "Hotfix", "Service Pack", "Security Update", "Graphics", "Audio", "Chipset", "Antivirus"]
                    .iter().any(|skip| name.to_ascii_lowercase().contains(&skip.to_ascii_lowercase())) { continue; }
                let publisher = read_reg_string(root, &full, "Publisher").unwrap_or_default();
                let install = read_reg_string(root, &full, "InstallLocation").unwrap_or_default();
                let icon = read_reg_string(root, &full, "DisplayIcon").unwrap_or_default();
                let is_game = PUBLISHERS.iter().any(|value| publisher.to_ascii_lowercase().contains(&value.to_ascii_lowercase()))
                    || ["Game", "Edition", "Remastered", "Launcher", "Player"].iter().any(|value| name.to_ascii_lowercase().contains(&value.to_ascii_lowercase()))
                    || [r"\games\", r"\steamapps\", r"\epic games\", r"\.minecraft\"].iter().any(|value| install.to_ascii_lowercase().contains(value));
                if !is_game { continue; }
                let icon_path = icon.split(',').next().unwrap_or("").trim().trim_matches('"');
                let exe = if icon_path.to_ascii_lowercase().ends_with(".exe") && std::path::Path::new(icon_path).is_file() {
                    icon_path.to_owned()
                } else { top_level_exe(std::path::Path::new(&install)).map(|path| path_string(&path)).unwrap_or_default() };
                if exe.is_empty() { continue; }
                let exe_name = std::path::Path::new(&exe).file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
                if ["unins", "uninstall", "crashhandler", "crash_report", "installer"].iter().any(|part| exe_name.contains(part)) { continue; }
                let install = if install.is_empty() { std::path::Path::new(&exe).parent().map(path_string).unwrap_or_default() } else { install };
                let uid = format!("Reg_{}", NameNormalizer::normalize(&name));
                if seen.iter().any(|value: &String| value.eq_ignore_ascii_case(&uid)) { continue; }
                seen.push(uid.clone());
                let mut found = game(&name, "Registry", &exe, &install, &exe, "", &uid);
                found.raw_name = Some(name);
                games.push(found);
            }
        }
        games
    }
}
