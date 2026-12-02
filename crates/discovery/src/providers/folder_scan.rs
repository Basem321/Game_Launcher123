use super::common::{child_dirs, fixed_drive_roots, game, path_string};
use super::GameProvider;
use radial_core::models::DetectedGame;
use radial_core::naming::{NameCleaner, NameNormalizer, TitleSanity};
use std::path::{Path, PathBuf};

pub struct FolderScanProvider;

impl GameProvider for FolderScanProvider {
    fn name(&self) -> &'static str { "FolderScan" }
    fn discover(&self) -> Vec<DetectedGame> {
        let mut desktops = Vec::new();
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            desktops.push(profile.join("Desktop"));
        }
        if let Some(public) = std::env::var_os("PUBLIC").map(PathBuf::from) {
            desktops.push(public.join("Desktop"));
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
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            containers.extend([profile.join("Games"), profile.join("Saved Games"), profile.join("Documents").join("My Games")]);
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) { containers.push(local.join("Games")); }
        for root in fixed_drive_roots() {
            if let Ok(entries) = std::fs::read_dir(root) {
                containers.extend(entries.filter_map(Result::ok).map(|entry| entry.path())
                    .filter(|path| path.is_dir() && is_game_container(path.file_name().and_then(|v| v.to_str()).unwrap_or(""))));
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
    fn scan_desktop_directories(&self, desktop: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        for dir in child_dirs(desktop) {
            let name = dir.file_name().and_then(|value| value.to_str()).unwrap_or("");
            if is_excluded(name) { continue; }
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
        let Some(raw) = dir.file_name().and_then(|value| value.to_str()) else { return };
        if is_excluded(raw) { return; }
        let mut candidates = child_exes(dir, 2);
        candidates.retain(|path| !super::common::is_helper_exe(path));
        if candidates.is_empty() { return; }
        let exe = candidates.iter().find(|path| {
            let stem = path.file_stem().and_then(|value| value.to_str()).unwrap_or("");
            normalize(raw).contains(&normalize(stem)) || normalize(stem).contains(&normalize(raw))
        }).cloned().or_else(|| candidates.first().cloned()).unwrap();
        let clean = if TitleSanity::is_sane_name(Some(raw)) { NameCleaner::clean(raw) } else { raw.to_owned() };
        if clean.trim().is_empty() { return; }
        let uid = format!("FS_{}", NameNormalizer::normalize(&clean));
        if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) { return; }
        seen.push(uid.clone());
        let mut found = game(&clean, "FolderScan", &path_string(&exe), &path_string(dir), &path_string(&exe), "", &uid);
        found.raw_name = Some(raw.to_owned());
        games.push(found);
    }

    fn scan_shortcuts(&self, folder: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) {
                self.scan_lnk(&path, games, seen);
                continue;
            }
            if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("url")) { continue; }
            let Some(name) = path.file_stem().and_then(|value| value.to_str()) else { continue };
            if is_excluded_shortcut(name) { continue; }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some(target) = text.lines().find_map(|line| line.trim().strip_prefix("URL=").or_else(|| line.trim().strip_prefix("url="))) else { continue };
            let clean = NameCleaner::clean(name);
            let app_id = target.strip_prefix("steam://rungameid/").unwrap_or("").trim_end_matches('/');
            let uid = if app_id.is_empty() { format!("URL_{}", NameNormalizer::normalize(&clean)) } else { format!("Steam_{app_id}") };
            if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) { continue; }
            seen.push(uid.clone());
            let mut found = game(&clean, "FolderScan", target, "", "", app_id, &uid);
            found.raw_name = Some(name.to_owned());
            games.push(found);
        }
    }

    fn scan_lnk(&self, path: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
        let Some(name) = path.file_stem().and_then(|value| value.to_str()) else { return };
        if is_excluded_shortcut(name) { return; }
        let clean = NameCleaner::clean(name);
        let clean = if clean.trim().is_empty() { name } else { &clean };
        let uid = format!("LNK_{}", NameNormalizer::normalize(clean));
        if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) { return; }
        let target = super::lnk::target(path);
        let (exe, install) = target.as_ref().filter(|target| target.is_file() && target.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")))
            .map(|target| (path_string(target), target.parent().map(path_string).unwrap_or_default()))
            .unwrap_or_default();
        seen.push(uid.clone());
        let mut found = game(clean, "FolderScan", &path_string(path), &install, &exe, "", &uid);
        found.raw_name = Some(name.to_owned());
        games.push(found);
    }
}

fn child_exes(root: &Path, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) { found.push(path); }
            else if depth > 0 && path.is_dir() && !is_excluded(path.file_name().and_then(|v| v.to_str()).unwrap_or("")) {
                found.extend(child_exes(&path, depth - 1));
            }
        }
    }
    found
}

fn is_game_container(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "game" || lower == "games" || lower.contains("games") || lower.contains("gaming") || lower == "steamlibrary"
}

fn is_excluded(name: &str) -> bool {
    name.is_empty() || name.starts_with('$') || name.starts_with('.') || name.to_ascii_lowercase().starts_with("radiallauncher")
        || ["Windows", "System32", "ProgramData", "node_modules", "bin", "obj", "build", "dist", "Temp", "Recovery"]
            .iter().any(|value| value.eq_ignore_ascii_case(name))
}

fn is_excluded_shortcut(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(" studio") || [
        "Antigravity", "Antigravity IDE", "Visual Studio", "Visual Studio Code", "Visual Studio 2022",
        "Cursor", "Flowgorithm", "NetMod", "Google Chrome", "Microsoft Edge", "Personal - Edge",
        "Telegram", "Discord", "Internet Download Manager", "OBS Studio", "OpenCode", "Firefox",
        "Opera", "Brave", "Spotify", "VLC media player", "7-Zip", "WinRAR", "Notepad++", "Paint",
        "Calculator", "Snipping Tool", "PowerShell", "Terminal", "Command Prompt", "Steam",
        "Epic Games Launcher", "Riot Client", "Battle.net", "EA", "Ubisoft Connect", "GOG GALAXY",
    ]
        .iter().any(|value| value.eq_ignore_ascii_case(name))
}

fn normalize(value: &str) -> String { value.chars().filter(|ch| ch.is_alphanumeric()).flat_map(char::to_lowercase).collect() }

#[cfg(test)]
mod tests {
    use super::FolderScanProvider;
    use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

    #[test]
    fn desktop_game_container_scans_children_instead_of_the_container() {
        let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!(
                "radial-folder-scan-{}",
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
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
}
