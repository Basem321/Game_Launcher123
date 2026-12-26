//! Atomic `library.json` v2 cache persistence (extracted from
//! scan_service.rs to respect the 300-line file limit).

use radial_core::models::DetectedGame;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
struct LibraryV2Cache {
    schema: u32,
    #[serde(rename = "generatedAt", default)]
    generated_at: String,
    #[serde(default)]
    games: Vec<DetectedGame>,
}

fn not_own_launcher(game: &DetectedGame) -> bool {
    !radial_core::naming::is_own_launcher_entry(
        &game.name,
        &game.install_dir,
        &game.exe_path,
        &game.launch_target,
    )
}

pub fn load_library_cache(path: &Path) -> Vec<DetectedGame> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    // BUG-082: tolerate a BOM-prefixed cache instead of discarding it.
    let raw = raw.trim_start_matches('\u{feff}');
    let games = if raw.trim_start().starts_with('{') {
        serde_json::from_str::<LibraryV2Cache>(raw)
            .map(|c| if c.schema == 2 { c.games } else { Vec::new() })
            .unwrap_or_default()
    } else {
        serde_json::from_str::<Vec<DetectedGame>>(raw).unwrap_or_default()
    };
    games.into_iter().filter(not_own_launcher).collect()
}

pub fn save_library_cache_atomic(path: &Path, games: &[DetectedGame]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // BUG-082: preserve an existing corrupt cache verbatim before any
    // overwrite, so a later save cannot destroy the only copy.
    if let Ok(existing) = fs::read(path) {
        let parseable = serde_json::from_slice::<LibraryV2Cache>(&existing)
            .map(|c| c.schema == 2)
            .unwrap_or(false)
            || serde_json::from_slice::<Vec<DetectedGame>>(&existing).is_ok();
        if !parseable {
            let backup = path.with_extension("json.bak");
            let _ = write_bytes_atomic(&backup, &existing);
        }
    }
    let payload = LibraryV2Cache {
        schema: 2,
        generated_at: utc_now_iso8601(),
        games: games.to_vec(),
    };
    let json = serde_json::to_vec_pretty(&payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_bytes_atomic(path, &json)
}

/// Unique-temp + fsync + rename (BUG-058): the previous fixed
/// `{path}.tmp` name raced between concurrent writers and had no
/// durability sync before the rename.
fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("library.json");
    let mut tmp_path = None;
    let mut tmp_file = None;
    for _ in 0..100 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            path.with_file_name(format!("{file_name}.tmp-{}-{seq}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                tmp_path = Some(candidate);
                tmp_file = Some(file);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let tmp_path = tmp_path.ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not reserve a unique temp file",
        )
    })?;
    let cleanup = TempCleanup(tmp_path.clone());
    let mut file = tmp_file.expect("temp reserved above");
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp_path, path)?;
    drop(cleanup);
    Ok(())
}

struct TempCleanup(PathBuf);
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (no extra time dependency).
fn utc_now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (hour, minute, second) = (
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    );
    // Civil-from-days algorithm (Howard Hinnant), epoch 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_library_never_returns_own_launcher_but_allows_radial_game() {
        let dir = std::env::temp_dir().join(format!("radial-lib-cache-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("library.json");
        let entry = |uid: &str, name: &str, exe: &str| {
            serde_json::json!({
                "UniqueId": uid, "Name": name, "Source": "FolderScan",
                "LaunchTarget": exe, "LaunchArgs": "", "InstallDir": r"D:\Games",
                "ExePath": exe, "SteamAppId": "", "RawName": name
            })
        };
        let payload = serde_json::json!({
            "schema": 2, "generatedAt": "2026-12-24T00:00:00Z",
            "games": [
                entry("LNK_radial", "Radial Launcher", r"C:\Program Files\RadialGuard\launcher-ui.exe"),
                entry("Steam_999", "Radial", r"D:\Games\Radial\Radial.exe")
            ]
        });
        fs::write(&path, payload.to_string()).unwrap();
        let loaded = load_library_cache(&path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Radial");
        let _ = fs::remove_dir_all(&dir);
    }
}
