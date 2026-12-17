//! Dynamic, positive game-install evidence used by non-store providers.
//!
//! FolderScan and Registry see arbitrary executables on a machine. Instead of
//! trusting names or a static app blacklist, a candidate is only reported as a
//! game when its installation tree contains structural game evidence:
//! game-engine runtimes, store/anti-cheat/middleware SDKs, game data archives,
//! console payloads, or a known game-runtime layout. Desktop applications
//! (Electron/Chromium apps, .NET utilities, launchers, office/dev tools) carry
//! none of these markers and are rejected.

use std::collections::VecDeque;
use std::path::Path;

const MAX_DEPTH: usize = 3;
const MAX_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GameEvidence {
    pub(crate) score: u32,
    pub(crate) engine: bool,
    pub(crate) strong: bool,
}

impl GameEvidence {
    pub(crate) fn is_game(&self) -> bool {
        self.strong || self.engine
    }

    fn add(&mut self, score: u32, engine: bool, strong: bool) {
        self.score = self.score.saturating_add(score);
        self.engine |= engine;
        self.strong |= strong;
    }
}

fn ext_of(name: &str) -> &str {
    name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("")
}

/// Inspect an installation/executable directory tree for positive game markers.
/// Bounded breadth-first scan: shallow markers are found first, symlink/reparse
/// loops cannot occur (depth cap), and huge application folders are capped.
pub(crate) fn inspect_install(root: &Path) -> GameEvidence {
    let mut evidence = GameEvidence::default();
    if !root.is_dir() {
        return evidence;
    }
    let mut queue = VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut visited = 0usize;
    let (mut has_bdt, mut has_bhd) = (false, false);
    let (mut has_profiles, mut has_versions, mut has_saves, mut has_libraries) =
        (false, false, false, false);

    'scan: while let Some((dir, depth)) = queue.pop_front() {
        if evidence.strong && evidence.score >= 240 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let dir_lower = dir
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let in_paks = dir_lower == "paks";
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_ENTRIES {
                break 'scan;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if kind.is_dir() {
                if matches!(
                    name.as_str(),
                    "node_modules" | ".git" | "__pycache__" | "locales"
                ) {
                    continue;
                }
                if matches!(name.as_str(), "easyanticheat" | "battleye" | "renpy") {
                    evidence.add(100, true, true);
                }
                if depth == 0 {
                    match name.as_str() {
                        "versions" => has_versions = true,
                        "saves" => has_saves = true,
                        "libraries" => has_libraries = true,
                        _ => {}
                    }
                }
                if depth < MAX_DEPTH {
                    queue.push_back((entry.path(), depth + 1));
                }
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            if depth == 0 && name == "launcher_profiles.json" {
                has_profiles = true;
            }
            if matches!(name.as_str(), "unityplayer.dll" | "gameassembly.dll")
                || name.starts_with("unitycrashhandler")
            {
                evidence.add(40, true, false);
            }
            if dir_lower == "win64"
                && (name.ends_with("-win64-shipping.exe") || name.ends_with("-shipping.exe"))
            {
                evidence.add(60, true, false);
            }
            if name.starts_with("manifest_ufsfiles") || name.starts_with("manifest_nonufsfiles") {
                evidence.add(60, true, true);
            }
            if matches!(
                name.as_str(),
                "globalgamemanagers" | "data.unity3d" | "assembly-csharp.dll"
            ) {
                evidence.add(35, true, false);
            }
            if matches!(name.as_str(), "gameinfo.txt" | "gameinfo.gi") {
                evidence.add(70, true, true);
            }
            if name == "data.win" && size >= 1024 {
                evidence.add(70, true, true);
            }
            if name.starts_with("rgss") && name.ends_with(".dll") {
                evidence.add(70, true, true);
            }
            if matches!(
                name.as_str(),
                "steam_api.dll" | "steam_api64.dll" | "galaxy.dll" | "galaxy64.dll"
            ) || (name.starts_with("eossdk") && name.ends_with(".dll"))
                || (name.starts_with("bink") && name.ends_with(".dll"))
                || (name.starts_with("oo2core_") && name.ends_with(".dll"))
            {
                evidence.add(90, true, true);
            }
            if name.ends_with(".dll")
                && (name.contains("dlss") || name.contains("reshade") || name.starts_with("nvngx_"))
            {
                evidence.add(80, true, true);
            }
            if name.starts_with("goggame-")
                && (name.ends_with(".info") || name.ends_with(".script"))
            {
                evidence.add(100, true, true);
            }
            let ext = ext_of(&name);
            if size >= 1024 {
                if ext.ends_with("bdt") {
                    has_bdt = true;
                }
                if ext.ends_with("bhd") {
                    has_bhd = true;
                }
                if ext == "pck" {
                    evidence.add(60, true, false);
                }
                if ext == "rpa" {
                    evidence.add(70, true, true);
                }
                if matches!(
                    ext,
                    "vpk"
                        | "pk3"
                        | "pk4"
                        | "bsa"
                        | "ba2"
                        | "rpf"
                        | "cpk"
                        | "sga"
                        | "big"
                        | "nsp"
                        | "xci"
                        | "nca"
                        | "ucas"
                        | "utoc"
                        | "uasset"
                        | "umap"
                ) {
                    evidence.add(70, true, true);
                }
                if ext == "pak" && in_paks {
                    evidence.add(70, true, true);
                }
                if ext == "elf" && size >= 1_000_000 {
                    evidence.add(100, true, true);
                }
            }
        }
    }
    if has_bdt && has_bhd {
        evidence.add(100, true, true);
    }
    if has_profiles && (has_versions || has_saves || has_libraries) {
        evidence.add(100, true, true);
    }
    evidence
}

/// True when either the registered install directory or the executable's own
/// directory carries positive game evidence.
pub(crate) fn paths_have_game_evidence(install_dir: &Path, exe_path: &Path) -> bool {
    if install_dir.is_dir() && inspect_install(install_dir).is_game() {
        return true;
    }
    exe_path
        .parent()
        .is_some_and(|parent| parent != install_dir && inspect_install(parent).is_game())
}

#[cfg(test)]
#[path = "evidence_tests.rs"]
mod tests;
