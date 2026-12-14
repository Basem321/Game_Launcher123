use super::common::{game, path_string, top_level_exe};
use super::GameProvider;
use crate::registry::{enum_subkeys, read_reg_dword, read_reg_string};
use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const HKLM_UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const HKLM_WOW_UNINSTALL: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
const HKCU_UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const EXCLUDED_NAME_PARTS: &[&str] = &[
    "Driver",
    "Runtime",
    "Redistributable",
    "Visual C++",
    "DirectX",
    ".NET",
    "SDK",
    "Update for",
    "Hotfix",
    "Service Pack",
    "Security Update",
    "Graphics",
    "Intel(R)",
    "Realtek",
    "Audio",
    "Chipset",
    "Framework Service",
    "McAfee",
    "Antivirus",
    "Vanguard",
    "Git",
    "WinRAR",
    "7-Zip",
];
const EXCLUDED_LAUNCHERS: &[&str] = &[
    "Steam",
    "Riot Client",
    "Epic Games Launcher",
    "Battle.net",
    "EA",
    "EA Desktop",
    "Ubisoft Connect",
    "GOG GALAXY",
    "Origin",
    "Riot Vanguard",
];
const PUBLISHERS: &[&str] = &[
    "Electronic Arts",
    "EA",
    "Ubisoft",
    "Bethesda",
    "CD Projekt",
    "Rockstar Games",
    "2K",
    "Activision",
    "Blizzard",
    "Capcom",
    "Bandai Namco",
    "Square Enix",
    "SEGA",
    "Warner Bros",
    "Sony Interactive",
    "PlayStation",
    "Xbox Game Studios",
    "Microsoft Studios",
    "Epic Games",
    "Riot Games",
    "Valve",
    "FromSoftware",
    "GOG",
    "Paradox",
    "Techland",
    "Remedy",
    "Focus Home",
    "Focus Entertainment",
    "Deep Silver",
    "THQ Nordic",
    "Krafton",
    "miHoYo",
    "HoYoverse",
    "Mojang",
    "Devolver Digital",
    "Koei Tecmo",
    "Konami",
    "IO Interactive",
    "Bungie",
    "Crytek",
    "Gearbox",
    "Obsidian",
    "Respawn",
    "BioWare",
    "Naughty Dog",
    "Insomniac",
    "Santa Monica",
    "Lucasfilm",
    "LucasArts",
    "THQ",
    "Atari",
    "Telltale",
];

pub struct RegistryProvider;

impl GameProvider for RegistryProvider {
    fn name(&self) -> &'static str {
        "Registry"
    }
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
                if is_system_component(read_reg_dword(root, &full, "SystemComponent")) {
                    continue;
                }
                let Some(name) = read_reg_string(root, &full, "DisplayName")
                    .filter(|name| !name.trim().is_empty())
                else {
                    continue;
                };
                if is_excluded_name(&name) {
                    continue;
                }
                let publisher = read_reg_string(root, &full, "Publisher").unwrap_or_default();
                let install = read_reg_string(root, &full, "InstallLocation").unwrap_or_default();
                let icon = read_reg_string(root, &full, "DisplayIcon").unwrap_or_default();
                // Installer caches under %ProgramData%\Package Cache hold
                // redistributable payloads (e.g. GameSDK.exe), never games.
                if in_package_cache(&install) || in_package_cache(&icon) {
                    continue;
                }
                // BUG-072: short publisher tokens ("EA", "2K") match as
                // whole words only â€” substring matching made "Team17"
                // an EA game via the "ea" inside "tEAM17"â†’"ea".
                let is_game = PUBLISHERS
                    .iter()
                    .any(|value| publisher_matches(&publisher, value))
                    || ["Game", "Edition", "Remastered", "Launcher", "Player"]
                        .iter()
                        .any(|value| {
                            name.to_ascii_lowercase()
                                .contains(&value.to_ascii_lowercase())
                        })
                    || [r"\games\", r"\steamapps\", r"\epic games\", r"\.minecraft\"]
                        .iter()
                        .any(|value| install.to_ascii_lowercase().contains(value));
                if !is_game {
                    continue;
                }
                let icon_path = parse_display_icon(&icon);
                let exe = if icon_path.to_ascii_lowercase().ends_with(".exe")
                    && std::path::Path::new(&icon_path).is_file()
                {
                    icon_path.to_owned()
                } else {
                    top_level_exe(std::path::Path::new(&install))
                        .map(|path| path_string(&path))
                        .unwrap_or_default()
                };
                if exe.is_empty() {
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

fn is_system_component(value: Option<u32>) -> bool {
    value == Some(1)
}

/// Whole-word publisher match for short tokens, substring for long
/// names (BUG-072).
fn publisher_matches(publisher: &str, wanted: &str) -> bool {
    if wanted.len() <= 3 {
        publisher
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| token.eq_ignore_ascii_case(wanted))
    } else {
        publisher
            .to_ascii_lowercase()
            .contains(&wanted.to_ascii_lowercase())
    }
}

/// Parses a DisplayIcon value: quoted paths may contain commas;
/// unquoted values end at the first comma. `%VAR%` segments in REG_SZ
/// values are expanded from the environment (BUG-072).
fn parse_display_icon(icon: &str) -> String {
    let trimmed = icon.trim();
    let path_part = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        trimmed.split(',').next().unwrap_or(trimmed)
    };
    let mut expanded = path_part.trim().to_owned();
    // Expand %NAME% for any env vars actually present (bounded loop).
    for _ in 0..16 {
        let Some(start) = expanded.find('%') else {
            break;
        };
        let Some(end_rel) = expanded[start + 1..].find('%') else {
            break;
        };
        let end = start + 1 + end_rel;
        let var = &expanded[start + 1..end];
        match std::env::var(var) {
            Ok(value) => {
                expanded = format!("{}{}{}", &expanded[..start], value, &expanded[end + 1..]);
            }
            Err(_) => break,
        }
    }
    expanded
}

/// Whole path-component check: installer caches live under a
/// literal `Package Cache` directory component.
fn in_package_cache(path: &str) -> bool {
    path.split(['\\', '/'])
        .any(|component| component.eq_ignore_ascii_case("Package Cache"))
}

fn is_excluded_name(name: &str) -> bool {
    // Registered services are not games: a standalone Service/Services
    // word in the Uninstall DisplayName (e.g. "GameSDK Service",
    // "Gaming Services") excludes the entry. Whole-word only, so
    // titles like "Serviceborne" survive; discovery from folders or
    // manual registration can still surface a genuine game whose
    // registered name contains the word.
    if name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| {
            token.eq_ignore_ascii_case("service") || token.eq_ignore_ascii_case("services")
        })
    {
        return true;
    }
    EXCLUDED_LAUNCHERS
        .iter()
        .any(|value| name.trim().eq_ignore_ascii_case(value))
        || EXCLUDED_NAME_PARTS.iter().any(|value| {
            // BUG-072: short parts ("Git", "SDK") match as whole words
            // so "Digital" is not excluded via the "git" inside it,
            // while "Example Git Runtime" still is.
            if value.len() <= 4 {
                name.split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|token| token.eq_ignore_ascii_case(value))
            } else {
                name.to_lowercase().contains(&value.to_lowercase())
            }
        })
}

#[cfg(test)]
#[path = "registry_provider_tests.rs"]
mod tests;
