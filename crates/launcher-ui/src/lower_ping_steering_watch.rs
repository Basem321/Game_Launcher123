//! Game-exit watcher for Lower the Ping! steering. After steering starts,
//! when the launched game process exits the launcher asks the helper to stop
//! so it restores its owned /32 routes and removes the Wintun adapter. The
//! check uses a Toolhelp process snapshot only (never a handle to the game).
//! Launcher exit is covered independently: the helper stops itself when its
//! pipe closes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static GENERATION: AtomicU64 = AtomicU64::new(0);
const POLL_MS: u64 = 2_000;
const MISSES_AFTER_SEEN: u32 = 2;
const GRACE_POLLS_NEVER_SEEN: u32 = 30;
const MAX_POLLS: u32 = 6 * 60 * 30; // 6 hours at 2 s

/// Pure exit decision: once the game has been observed running, stop after
/// two consecutive missing polls; if it was never observed (for example the
/// game failed to start), allow a 60 s grace window before stopping.
pub fn exit_decision(seen_running: bool, misses: u32) -> bool {
    if seen_running {
        misses >= MISSES_AFTER_SEEN
    } else {
        misses >= GRACE_POLLS_NEVER_SEEN
    }
}

/// Cancels any watcher started earlier (called on Stop and before a new start).
pub fn cancel_watchers() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

fn exe_basename(exe_path: &str) -> Option<String> {
    let name = std::path::Path::new(exe_path.trim())
        .file_name()?
        .to_str()?
        .trim();
    if name.is_empty() || name.len() > 255 || !name.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(name.to_owned())
}

/// Starts a background watcher for `exe_path`; returns false when the path
/// has no usable `.exe` basename (nothing is spawned).
pub fn spawn_exit_watcher(exe_path: String) -> bool {
    let Some(name) = exe_basename(&exe_path) else {
        return false;
    };
    #[cfg(not(windows))]
    {
        let _ = name;
        return false;
    }
    #[cfg(windows)]
    {
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            let mut seen = false;
            let mut misses = 0u32;
            for _ in 0..MAX_POLLS {
                std::thread::sleep(Duration::from_millis(POLL_MS));
                if GENERATION.load(Ordering::SeqCst) != generation {
                    return;
                }
                if process_running_by_name(&name) {
                    seen = true;
                    misses = 0;
                } else {
                    misses = misses.saturating_add(1);
                    if exit_decision(seen, misses) {
                        let _ = radial_steering::helper_support::request(
                            crate::lower_ping_steering::HELPER_PIPE,
                            r#"{"cmd":"stop"}"#,
                            1500,
                        );
                        return;
                    }
                }
            }
        });
        true
    }
}

#[cfg(windows)]
fn process_running_by_name(name: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let proc_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if proc_name.eq_ignore_ascii_case(name) {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_decision_waits_for_misses_after_game_was_seen() {
        assert!(!exit_decision(true, 0));
        assert!(!exit_decision(true, 1));
        assert!(exit_decision(true, 2));
    }

    #[test]
    fn exit_decision_allows_startup_grace_before_game_is_seen() {
        assert!(!exit_decision(false, 1));
        assert!(!exit_decision(false, 29));
        assert!(exit_decision(false, 30));
    }

    #[test]
    fn exe_basename_accepts_only_plain_exe_names() {
        assert_eq!(
            exe_basename(r"C:\Games\My Game\game.exe").as_deref(),
            Some("game.exe")
        );
        assert!(exe_basename("").is_none());
        assert!(exe_basename(r"C:\Games\readme.txt").is_none());
        assert!(exe_basename("game").is_none());
    }
}
