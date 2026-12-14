//! Background playtime tracker behind `features.playtime_lastplayed`.
//! Monitors launched game processes by executable name and path without leaking handles,
//! and merges elapsed minutes into `Documents\Game Groups\_playtime.json`.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// BUG-092: dedupe trackers per (game, exe) so repeated launches of
/// the same title do not spawn competing snapshot-polling threads.
static ACTIVE_TRACKERS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

pub fn track_launched_game(game_name: String, exe_path: String) {
    let target_exe = Path::new(exe_path.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if target_exe.is_empty() || game_name.trim().is_empty() {
        return;
    }
    let target_path = normalize_path(&exe_path);
    let dedupe_key = format!("{game_name}\u{1f}{target_path}");
    {
        let active = ACTIVE_TRACKERS.get_or_init(|| std::sync::Mutex::new(Default::default()));
        let mut guard = active.lock().unwrap_or_else(|p| p.into_inner());
        if !guard.insert(dedupe_key.clone()) {
            return;
        }
    }
    let dedupe_key_for_thread = dedupe_key.clone();
    std::thread::spawn(move || {
        // Always release the dedupe slot when this tracker finishes.
        struct ReleaseKey(String);
        impl Drop for ReleaseKey {
            fn drop(&mut self) {
                if let Some(active) = ACTIVE_TRACKERS.get() {
                    if let Ok(mut guard) = active.lock() {
                        guard.remove(&self.0);
                    }
                }
            }
        }
        let _release = ReleaseKey(dedupe_key_for_thread);
        // Wait up to 30s for the launched process to appear.
        let mut seen = false;
        for _ in 0..30 {
            if is_target_running(&target_exe, &target_path) {
                seen = true;
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        if !seen {
            return;
        }
        let started = Instant::now();
        while is_target_running(&target_exe, &target_path) {
            std::thread::sleep(Duration::from_secs(5));
        }
        let elapsed_minutes = started.elapsed().as_secs_f64() / 60.0;
        if elapsed_minutes < 0.05 {
            return;
        }
        if let Some(groups_dir) = dirs::document_dir().map(|p| p.join("Game Groups")) {
            if merge_playtime_file(
                &groups_dir.join("_playtime.json"),
                &game_name,
                elapsed_minutes,
            )
            .is_ok()
            {
                // Genuine exit event: the tracked launcher-started process ended.
                let _ = crate::audio::play_event("game_exit");
            }
        }
    });
}

fn is_target_running(target_exe: &str, target_path: &str) -> bool {
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let _snap = OwnedHandle(snap);
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_err() {
        return false;
    }
    loop {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let proc_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if proc_name.eq_ignore_ascii_case(target_exe) {
            let proc_path = query_process_path(entry.th32ProcessID).unwrap_or_default();
            if process_matches_target(&proc_name, &proc_path, target_exe, target_path) {
                return true;
            }
        }
        if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
            break;
        }
    }
    false
}

fn query_process_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let _owned = OwnedHandle(handle);
    let mut buf = vec![0u16; 4096];
    let mut len = buf.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

pub fn process_matches_target(
    proc_name: &str,
    proc_path: &str,
    target_exe: &str,
    target_path: &str,
) -> bool {
    if !proc_name.eq_ignore_ascii_case(target_exe) {
        return false;
    }
    let norm_target = normalize_path(target_path);
    if norm_target.is_empty() {
        return true;
    }
    let norm_proc = normalize_path(proc_path);
    !norm_proc.is_empty() && norm_proc == norm_target
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('\\', "/").to_ascii_lowercase()
}

pub fn merge_playtime_file(path: &Path, game_name: &str, added_minutes: f64) -> Result<(), String> {
    // BUG-093: locked atomic update through the shared store — the
    // previous fixed-name .tmp raced between tracker threads and a
    // corrupt file was silently reset to {} (losing all history).
    if !added_minutes.is_finite() || added_minutes <= 0.0 {
        return Err("added_minutes must be positive".to_owned());
    }
    let game_name_owned = game_name.to_owned();
    crate::json_store::update_json_object(path, |obj| {
        // Reuse the pure map-merge (case-insensitive key reuse +
        // centi-minute rounding) inside the locked atomic update.
        let current_json = serde_json::Value::Object(obj.clone()).to_string();
        let merged = merge_playtime_map(&current_json, &game_name_owned, added_minutes)?;
        let parsed: BTreeMap<String, f64> =
            serde_json::from_str(&merged).map_err(|e| e.to_string())?;
        *obj = serde_json::to_value(parsed)
            .map_err(|e| e.to_string())?
            .as_object()
            .cloned()
            .unwrap_or_default();
        Ok(())
    })?;
    Ok(())
}

pub fn merge_playtime_map(
    existing_json: &str,
    game_name: &str,
    added_minutes: f64,
) -> Result<String, String> {
    if !added_minutes.is_finite() || added_minutes <= 0.0 {
        return Err("added_minutes must be positive".to_owned());
    }
    let mut map: BTreeMap<String, f64> = serde_json::from_str(existing_json).unwrap_or_default();
    let key = map
        .keys()
        .find(|k| k.eq_ignore_ascii_case(game_name))
        .cloned()
        .unwrap_or_else(|| game_name.to_owned());
    let current = map.get(&key).copied().unwrap_or(0.0);
    map.insert(key, ((current + added_minutes) * 100.0).round() / 100.0);
    serde_json::to_string_pretty(&map).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{merge_playtime_map, process_matches_target};

    #[test]
    fn merges_playtime_without_overwriting_existing_entries() {
        let initial = r#"{"Other Game": 42.5, "Sample Game": 10.0}"#;
        let updated = merge_playtime_map(initial, "sample game", 5.25).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["Other Game"], 42.5);
        assert_eq!(parsed["Sample Game"], 15.25);
    }

    #[test]
    fn process_matching_requires_matching_path_when_target_path_is_known() {
        assert!(process_matches_target(
            "game.exe",
            r"D:\Games\TitleA\game.exe",
            "game.exe",
            r"d:/games/titlea/game.exe"
        ));
        assert!(!process_matches_target(
            "game.exe",
            r"D:\Other\game.exe",
            "game.exe",
            r"D:\Games\TitleA\game.exe"
        ));
    }
}
