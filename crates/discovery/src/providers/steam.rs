use super::common::{game, path_string, primary_game_exe};
use super::GameProvider;
use crate::registry::{read_hkcu_string, read_hklm_string};
use radial_core::models::DetectedGame;
use radial_core::parsing::{VdfParser, VdfValue};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct SteamProvider;

impl SteamProvider {
    fn steam_path() -> Option<PathBuf> {
        [
            read_hkcu_string(r"Software\Valve\Steam", "SteamPath"),
            read_hklm_string(r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        ]
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .find(|path| path.is_dir())
    }

    fn library_paths(steam_path: &Path) -> Vec<PathBuf> {
        let mut paths = vec![steam_path.to_path_buf()];
        let file = steam_path.join("steamapps").join("libraryfolders.vdf");
        let Ok(text) = std::fs::read_to_string(file) else {
            return paths;
        };
        let root = VdfParser::parse(&text);
        let libraries = root.get_section("libraryfolders").unwrap_or(&root);
        for (_, value) in libraries.entries.values() {
            let candidate = match value {
                VdfValue::Str(path) => Some(path.as_str()),
                VdfValue::Section(section) => section.get_str("path"),
            };
            if let Some(path) = candidate.map(PathBuf::from).filter(|path| path.is_dir()) {
                if !paths.iter().any(|existing| {
                    existing
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&path.to_string_lossy())
                }) {
                    paths.push(path);
                }
            }
        }
        paths
    }

    fn parse_manifest(file: &Path, steamapps: &Path) -> Option<DetectedGame> {
        let text = std::fs::read_to_string(file).ok()?;
        let root = VdfParser::parse(&text);
        let state = root.get_section("AppState").unwrap_or(&root);
        let app_id = state.get_str("appid")?;
        let name = state.get_str("name")?;
        // AppID 480 ("Spacewar") is Steam's placeholder/test app, used by
        // emulated or cracked titles; it is never a real library game.
        let placeholder_id = app_id.trim().parse::<u64>().is_ok_and(|id| id == 480);
        if placeholder_id
            || radial_core::naming::GameIdentityGate::is_placeholder_title(
                Some(name),
                Some(app_id.trim()),
            )
        {
            return None;
        }
        if [
            "Soundtrack",
            "Dedicated Server",
            "SDK",
            "Steamworks Common",
            "Steam Linux Runtime",
            "Proton",
            "Steamworks Shared",
            "Redistribut",
        ]
        .iter()
        .any(|part| {
            name.to_ascii_lowercase()
                .contains(&part.to_ascii_lowercase())
        }) {
            return None;
        }
        // BUG-083: a present-but-unparseable stateflags is NOT treated
        // as installed (fail closed); a missing one keeps legacy behavior.
        if let Some(flags) = state.get_str("stateflags") {
            match flags.parse::<u32>() {
                Ok(value) if value & 4 == 0 => return None,
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        // BUG-066: manifest installdir must stay inside steamapps\common.
        let install_dir =
            super::common::contained_join(&steamapps.join("common"), state.get_str("installdir")?)?;
        if !install_dir.is_dir() {
            return None;
        }
        let exe = primary_game_exe(&install_dir, name)
            .map(|path| path_string(&path))
            .unwrap_or_default();
        let install = path_string(&install_dir);
        Some(game(
            name,
            "Steam",
            &format!("steam://rungameid/{app_id}"),
            &install,
            &exe,
            app_id,
            &format!("Steam_{app_id}"),
        ))
    }
}

impl GameProvider for SteamProvider {
    fn name(&self) -> &'static str {
        "Steam"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let Some(steam) = Self::steam_path() else {
            return Vec::new();
        };
        let mut games = Vec::new();
        for library in Self::library_paths(&steam) {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            let steamapps = library.join("steamapps");
            let Ok(entries) = std::fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                let path = entry.path();
                let is_manifest = path
                    .file_name()
                    .and_then(|v| v.to_str())
                    .is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"));
                if is_manifest {
                    if let Some(game) = Self::parse_manifest(&path, &steamapps) {
                        games.push(game);
                    }
                }
            }
        }
        games
    }
}

/// Steam library root folders (main install + `libraryfolders.vdf` entries).
/// Read-only; used to exclude launcher library containers from companion
/// install-folder matching.
pub fn steam_library_roots() -> Vec<PathBuf> {
    let Some(steam) = SteamProvider::steam_path() else {
        return Vec::new();
    };
    SteamProvider::library_paths(&steam)
}

#[cfg(test)]
mod tests {
    use super::SteamProvider;
    use crate::providers::common::primary_game_exe;
    use radial_core::parsing::VdfParser;
    use serde::Deserialize;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        acf: String,
        expected: Expected,
    }
    #[derive(Deserialize)]
    struct Expected {
        appid: String,
        name: String,
        installdir: Option<String>,
        #[serde(rename = "stateFlags")]
        state_flags: String,
    }

    #[test]
    fn acf_fixtures_match_manifest_fields() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../../tests/fixtures/acf.json")).unwrap();
        for case in fixture.cases {
            let root = VdfParser::parse(&case.acf);
            let state = root.get_section("AppState").unwrap();
            assert_eq!(state.get_str("appid"), Some(case.expected.appid.as_str()));
            assert_eq!(state.get_str("name"), Some(case.expected.name.as_str()));
            assert_eq!(
                state.get_str("installdir"),
                case.expected.installdir.as_deref()
            );
            assert_eq!(
                state.get_str("stateflags"),
                Some(case.expected.state_flags.as_str())
            );
        }
    }

    #[test]
    fn steam_manifest_skips_spacewar_placeholder_and_keeps_real_game() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!(
                "steam-placeholder-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let steamapps = root.join("steamapps");
        for (appid, name) in [
            ("480", "Spacewar"),
            ("0480", "Spacewar"),
            ("123", "Spacewar"),
        ] {
            let dir = steamapps.join("common").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let manifest = steamapps.join(format!("appmanifest_{appid}.acf"));
            std::fs::write(
                &manifest,
                format!(
                    "\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"name\"\t\t\"{name}\"\n\t\"stateflags\"\t\"4\"\n\t\"installdir\"\t\"{name}\"\n}}\n"
                ),
            )
            .unwrap();
            assert!(
                SteamProvider::parse_manifest(&manifest, &steamapps).is_none(),
                "{appid}/{name} must be rejected"
            );
        }
        let real_dir = steamapps.join("common").join("RealGame");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real = steamapps.join("appmanifest_100.acf");
        std::fs::write(
            &real,
            "\"AppState\"\n{\n\t\"appid\"\t\t\"100\"\n\t\"name\"\t\t\"Real Game\"\n\t\"stateflags\"\t\"4\"\n\t\"installdir\"\t\"RealGame\"\n}\n",
        )
        .unwrap();
        let game = SteamProvider::parse_manifest(&real, &steamapps).unwrap();
        assert_eq!(game.name, "Real Game");
        assert_eq!(game.steam_app_id, "100");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn steam_binary_selection_prefers_shipping_over_helper_and_launcher() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/review-audit/launcher")
            .join(format!(
                "steam-primary-exe-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let install = root.join("Game");
        let shipping_dir = install.join("Binaries").join("Win64");
        std::fs::create_dir_all(&shipping_dir).unwrap();
        std::fs::write(install.join("A_UnityCrashHandler64.exe"), [0; 100]).unwrap();
        std::fs::write(install.join("GameLauncher.exe"), [0; 1000]).unwrap();
        let shipping = shipping_dir.join("Game-Win64-Shipping.exe");
        std::fs::write(&shipping, [0; 10]).unwrap();

        assert_eq!(
            primary_game_exe(&install, "Game").as_deref(),
            Some(shipping.as_path())
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
