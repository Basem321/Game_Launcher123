use super::common::{child_dirs, fixed_drive_roots, game, path_string};
use super::GameProvider;
use radial_core::models::DetectedGame;
use radial_core::naming::{NameCleaner, NameNormalizer, TitleSanity};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub struct FolderScanProvider;

impl GameProvider for FolderScanProvider {
    fn name(&self) -> &'static str {
        "FolderScan"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        let mut desktops = Vec::new();
        if let Some(known_desktop) = known_folder_path(&windows::Win32::UI::Shell::FOLDERID_Desktop)
        {
            push_unique_dir(&mut desktops, known_desktop);
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            push_unique_dir(&mut desktops, profile.join("Desktop"));
        }
        if let Some(public) = std::env::var_os("PUBLIC").map(PathBuf::from) {
            push_unique_dir(&mut desktops, public.join("Desktop"));
        }

        let mut games = Vec::new();
        let mut seen = Vec::new();
        for desktop in &desktops {
            self.scan_shortcuts(desktop, &mut games, &mut seen);
        }
        for desktop in desktops {
            self.scan_desktop_directories(&desktop, &mut games, &mut seen);
        }

        let mut containers = Vec::new();
        if let Some(known_docs) = known_folder_path(&windows::Win32::UI::Shell::FOLDERID_Documents)
        {
            push_unique_dir(&mut containers, known_docs.join("My Games"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            for p in [
                profile.join("Games"),
                profile.join("Saved Games"),
                profile.join("Documents").join("My Games"),
            ] {
                push_unique_dir(&mut containers, p);
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            containers.push(local.join("Games"));
        }
        for root in fixed_drive_roots() {
            if let Ok(entries) = std::fs::read_dir(root) {
                containers.extend(
                    entries
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .filter(|path| {
                            path.is_dir()
                                && is_game_container(
                                    path.file_name().and_then(|v| v.to_str()).unwrap_or(""),
                                )
                        }),
                );
            }
        }
        for container in containers {
            self.scan_shortcuts(&container, &mut games, &mut seen);
            for dir in child_dirs(&container) {
                self.scan_game_dir(&dir, &mut games, &mut seen);
            }
        }
        games
    }
}

impl FolderScanProvider {
    fn scan_desktop_directories(
        &self,
        desktop: &Path,
        games: &mut Vec<DetectedGame>,
        seen: &mut Vec<String>,
    ) {
        for dir in child_dirs(desktop) {
            let name = dir
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if is_excluded(name) {
                continue;
            }
            if is_game_container(name) {
                self.scan_shortcuts(&dir, games, seen);
                for child in child_dirs(&dir) {
                    self.scan_game_dir(&child, games, seen);
                }
            } else {
                self.scan_game_dir(&dir, games, seen);
            }
        }
    }

    fn scan_game_dir(&self, dir: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        let Some(raw) = dir.file_name().and_then(|value| value.to_str()) else {
            return;
        };
        if is_excluded(raw) {
            return;
        }
        let candidates = child_exes(dir, 2);
        let Some(exe) = super::common::select_primary_exe(candidates, Some(raw)) else {
            return;
        };
        let clean = if TitleSanity::is_sane_name(Some(raw)) {
            NameCleaner::clean(raw)
        } else {
            raw.to_owned()
        };
        if clean.trim().is_empty() {
            return;
        }
        let uid = format!("FS_{}", NameNormalizer::normalize(&clean));
        if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) {
            return;
        }
        seen.push(uid.clone());
        let mut found = game(
            &clean,
            "FolderScan",
            &path_string(&exe),
            &path_string(dir),
            &path_string(&exe),
            "",
            &uid,
        );
        found.raw_name = Some(raw.to_owned());
        games.push(found);
    }

    fn scan_shortcuts(&self, folder: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            {
                self.scan_lnk(&path, games, seen);
                continue;
            }
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("url"))
            {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|value| value.to_str()) else {
                continue;
            };
            if is_excluded_shortcut(name) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(target) = text.lines().find_map(|line| {
                line.trim()
                    .strip_prefix("URL=")
                    .or_else(|| line.trim().strip_prefix("url="))
            }) else {
                continue;
            };
            let clean = NameCleaner::clean(name);
            let app_id = target
                .strip_prefix("steam://rungameid/")
                .unwrap_or("")
                .trim_end_matches('/');
            let uid = if app_id.is_empty() {
                format!("URL_{}", NameNormalizer::normalize(&clean))
            } else {
                format!("Steam_{app_id}")
            };
            if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) {
                continue;
            }
            seen.push(uid.clone());
            let mut found = game(&clean, "FolderScan", target, "", "", app_id, &uid);
            found.raw_name = Some(name.to_owned());
            games.push(found);
        }
    }

    fn scan_lnk(&self, path: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        let Some(name) = path.file_stem().and_then(|value| value.to_str()) else {
            return;
        };
        if is_excluded_shortcut(name) {
            return;
        }
        let Some(target) = super::lnk::target(path) else {
            return;
        };
        if !target.is_file()
            || !target.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("exe")
                    || ext.eq_ignore_ascii_case("bat")
                    || ext.eq_ignore_ascii_case("cmd")
            })
        {
            return;
        }
        let target_lower = path_string(&target).to_ascii_lowercase();
        if target_lower.contains("\\windows\\") {
            return;
        }
        let clean = NameCleaner::clean(name);
        let clean = if clean.trim().is_empty() {
            name
        } else {
            &clean
        };
        let uid = format!("LNK_{}", NameNormalizer::normalize(clean));
        if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) {
            return;
        }
        let exe = path_string(&target);
        let install = target.parent().map(path_string).unwrap_or_default();
        seen.push(uid.clone());
        let mut found = game(
            clean,
            "FolderScan",
            &path_string(path),
            &install,
            &exe,
            "",
            &uid,
        );
        found.raw_name = Some(name.to_owned());
        games.push(found);
    }
}

fn child_exes(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                found.push(path);
            } else if depth > 0
                && path.is_dir()
                && !is_excluded(path.file_name().and_then(|v| v.to_str()).unwrap_or(""))
            {
                found.extend(child_exes(&path, depth - 1));
            }
        }
    }
    found
}

fn is_game_container(name: &str) -> bool {
    [
        "game",
        "games",
        "gaming",
        "steamlibrary",
        "xboxgames",
        "pc games",
        "my games",
    ]
    .iter()
    .any(|container| name.eq_ignore_ascii_case(container))
}

fn push_unique_dir(list: &mut Vec<PathBuf>, dir: PathBuf) {
    let norm = dir.to_string_lossy().to_ascii_lowercase();
    if !list
        .iter()
        .any(|existing| existing.to_string_lossy().to_ascii_lowercase() == norm)
    {
        list.push(dir);
    }
}

fn known_folder_path(folder_id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let raw = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) }.ok()?;
    let mut len = 0usize;
    unsafe {
        while *raw.0.add(len) != 0 {
            len += 1;
        }
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(raw.0, len));
        CoTaskMemFree(Some(raw.0.cast()));
        (!path.trim().is_empty()).then(|| PathBuf::from(path))
    }
}

fn is_excluded(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('$')
        || name.starts_with('.')
        || name.to_ascii_lowercase().starts_with("radiallauncher")
        || [
            "Windows",
            "System32",
            "ProgramData",
            "node_modules",
            "bin",
            "obj",
            "build",
            "dist",
            "Temp",
            "Recovery",
        ]
        .iter()
        .any(|value| value.eq_ignore_ascii_case(name))
}

fn is_excluded_shortcut(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(" studio")
        || excluded_shortcut_names().contains(&name.to_lowercase())
}

#[derive(Deserialize)]
struct NameFilters {
    #[serde(default, rename = "ExcludedShortcutNames")]
    excluded_shortcut_names: Vec<String>,
}

fn excluded_shortcut_names() -> &'static std::collections::HashSet<String> {
    static FILTERS: OnceLock<std::collections::HashSet<String>> = OnceLock::new();
    FILTERS.get_or_init(|| {
        serde_json::from_str::<NameFilters>(include_str!(
            "../../../../assets/data/name_filters.json"
        ))
        .map(|filters| {
            filters
                .excluded_shortcut_names
                .into_iter()
                .map(|name| name.to_lowercase())
                .collect()
        })
        .unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::{is_excluded_shortcut, is_game_container, FolderScanProvider};
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn desktop_game_container_scans_children_instead_of_the_container() {
        let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!(
                "radial-folder-scan-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let container = scratch.join("Games");
        let title = container.join("ExampleTitle");
        fs::create_dir_all(&title).unwrap();
        fs::write(title.join("Program.exe"), b"fixture").unwrap();

        let mut games = Vec::new();
        FolderScanProvider.scan_desktop_directories(&scratch, &mut games, &mut Vec::new());

        assert_eq!(games.len(), 1);
        assert_eq!(games[0].raw_name.as_deref(), Some("ExampleTitle"));
        assert!(PathBuf::from(&games[0].install_dir).ends_with("ExampleTitle"));
        fs::remove_dir_all(scratch).unwrap();
    }

    #[test]
    fn container_and_shortcut_filters_match_shared_csharp_data() {
        assert!(is_game_container("Games"));
        assert!(!is_game_container("Epic Games"));
        assert!(!is_game_container("Riot Games"));
        assert!(is_excluded_shortcut("Cursor"));
        assert!(is_excluded_shortcut("Visual Studio"));
    }
}
