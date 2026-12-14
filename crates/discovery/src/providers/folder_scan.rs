use super::common::{child_dirs, fixed_drive_roots, game, path_string};
use super::GameProvider;
use radial_core::models::DetectedGame;
use radial_core::naming::{NameCleaner, NameNormalizer, TitleSanity};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "folder_scan_support.rs"]
mod support;
#[cfg(test)]
#[path = "folder_scan_tests.rs"]
mod tests;

use support::{
    child_exes, exe_resembles_folder, is_excluded, is_excluded_shortcut, is_game_container,
    known_folder_path, push_unique_dir,
};

pub struct FolderScanProvider;

impl GameProvider for FolderScanProvider {
    fn name(&self) -> &'static str {
        "FolderScan"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&std::sync::atomic::AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &std::sync::atomic::AtomicBool) -> Vec<DetectedGame> {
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
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            self.scan_shortcuts(desktop, &mut games, &mut seen, cancel);
        }
        for desktop in desktops {
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            self.scan_desktop_directories(&desktop, &mut games, &mut seen, cancel);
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
            if cancel.load(Ordering::Relaxed) {
                return games;
            }
            self.scan_shortcuts(&container, &mut games, &mut seen, cancel);
            for dir in child_dirs(&container) {
                if cancel.load(Ordering::Relaxed) {
                    return games;
                }
                self.scan_game_dir(&dir, &mut games, &mut seen, false);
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
        cancel: &AtomicBool,
    ) {
        for dir in child_dirs(desktop) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let name = dir
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if is_excluded(name) {
                continue;
            }
            if is_game_container(name) {
                self.scan_shortcuts(&dir, games, seen, cancel);
                for child in child_dirs(&dir) {
                    self.scan_game_dir(&child, games, seen, false);
                }
            } else {
                self.scan_game_dir(&dir, games, seen, true);
            }
        }
    }

    fn scan_game_dir(
        &self,
        dir: &Path,
        games: &mut Vec<DetectedGame>,
        seen: &mut Vec<String>,
        require_resemblance: bool,
    ) {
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
        if require_resemblance && !exe_resembles_folder(raw, &exe) {
            return;
        }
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

    fn scan_shortcuts(
        &self,
        folder: &Path,
        games: &mut Vec<DetectedGame>,
        seen: &mut Vec<String>,
        cancel: &AtomicBool,
    ) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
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
            // BUG-068: only Steam rungameid .url shortcuts become games.
            let Some(app_id) = target
                .trim()
                .strip_prefix("steam://rungameid/")
                .map(|rest| rest.trim_end_matches('/'))
                .filter(|id| {
                    id.parse::<u64>().is_ok_and(|n| n > 0 && n != 480)
                        && id.bytes().all(|b| b.is_ascii_digit())
                })
            else {
                continue;
            };
            let uid = format!("Steam_{app_id}");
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
        // BUG-068/069: exe targets only; UNC skips the is_file probe
        // (dead shares hang on SMB timeouts) but keeps the ext check.
        let is_unc = path_string(&target).starts_with("\\\\");
        if !target
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            || (!is_unc && !target.is_file())
        {
            return;
        }
        // Normalize separators so the forward-slash spelling cannot bypass.
        let target_lower = path_string(&target).replace('/', "\\").to_ascii_lowercase();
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
