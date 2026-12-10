//! Background playtime tracker behind `features.playtime_lastplayed`.
//! Monitors launched game processes by executable name and path without leaking handles,
//! and merges elapsed minutes into `Documents\Game Groups\_playtime.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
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
    std::thread::spawn(move || {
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
    let mut buf = vec![0u16; 1024];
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
    let existing = fs::read_to_string(path).unwrap_or_else(|_| "{}".to_owned());
    let updated = merge_playtime_map(&existing, game_name, added_minutes)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&tmp, updated).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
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
