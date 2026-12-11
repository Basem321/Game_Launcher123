//! Bounded/cached loading helpers for agent config files (BUG-035/047/054).

use super::*;
use std::io::Read;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherGuardToggle {
    #[serde(default)]
    game_guard_enabled: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct FeaturesToggle {
    // BUG-054: accept both the generated snake_case key and the
    // hand-written PascalCase spelling used in docs/plans.
    #[serde(alias = "UseTauriLauncher")]
    use_tauri_launcher: bool,
}

impl KnownGames {
    /// Loads `%APPDATA%\RadialLauncher\library.json` and `guard.json`
    /// without mutating them. Cached by (mtime, len) of both files so
    /// detector evaluation bursts do not re-read/re-parse unchanged
    /// files, while any rewrite is picked up immediately (BUG-047).
    pub fn load_default() -> Self {
        let Some(dir) = launcher_data_dir() else {
            return Self::default();
        };
        fn stamp(path: &Path) -> Option<(u64, Option<std::time::SystemTime>)> {
            let meta = fs::metadata(path).ok()?;
            Some((meta.len(), meta.modified().ok()))
        }
        let library_path = dir.join("library.json");
        let guard_path = dir.join("guard.json");
        let key = (stamp(&library_path), stamp(&guard_path));
        type Stamp = Option<(u64, Option<std::time::SystemTime>)>;
        type CacheEntry = ((Stamp, Stamp), KnownGames);
        static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<CacheEntry>>> =
            std::sync::OnceLock::new();
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new(None));
        if let Ok(guard) = cache.lock() {
            if let Some((cached_key, games)) = guard.as_ref() {
                if *cached_key == key {
                    return games.clone();
                }
            }
        }
        let mut out = Self::from_library_file(&library_path);
        let prefs = load_user_prefs(&guard_path);
        out.activation_threshold = prefs.activation_threshold.max(1);
        out.check_graphics_dll = prefs.check_graphics_dll;
        for exe in prefs.manual_exes {
            let norm = ProtectedList::normalize_name(&exe);
            if !norm.is_empty() {
                out.manual_exes.insert(norm);
            }
        }
        if let Ok(mut guard) = cache.lock() {
            *guard = Some((key, out.clone()));
        }
        out
    }
}

/// BUG-035: bounded read for agent-loaded JSON (16 MiB). Oversized or
/// unreadable files yield None (same fail-safe defaults as before,
/// without unbounded allocation on a crafted local file).
pub(super) fn read_capped(path: &Path) -> Option<String> {
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let metadata = fs::metadata(path).ok()?;
    if metadata.len() > MAX_BYTES {
        eprintln!(
            "guard-agent: {} is {} bytes (over 16 MiB cap); ignoring",
            path.display(),
            metadata.len()
        );
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut raw = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut raw).ok()?;
    if raw.len() as u64 > MAX_BYTES {
        return None;
    }
    Some(raw)
}

pub fn is_tauri_launcher_enabled() -> bool {
    let Some(dir) = launcher_data_dir() else {
        return false;
    };
    read_capped(&dir.join("features.json"))
        .and_then(|raw| serde_json::from_str::<FeaturesToggle>(&raw).ok())
        .is_some_and(|f| f.use_tauri_launcher)
}

pub fn is_game_guard_enabled() -> bool {
    let Some(dir) = launcher_data_dir() else {
        return false;
    };
    read_capped(&dir.join("settings.json"))
        .and_then(|raw| serde_json::from_str::<LauncherGuardToggle>(&raw).ok())
        .is_some_and(|cfg| cfg.game_guard_enabled)
}
