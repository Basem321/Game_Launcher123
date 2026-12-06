use crate::library::KnownGames;
use crate::nt_path::nt_path_to_win32;
use crate::scorer::DetectionSignals;
use radial_core::guard::{ProtectedContext, ProtectedList};
use radial_ipc::GuardEvent;
use std::collections::HashMap;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const GRAPHICS_MODULES: &[&str] = &["d3d11.dll", "d3d12.dll", "vulkan-1.dll"];

#[derive(Debug, Clone)]
pub(super) struct ProcessInfo {
    pub image_path: String,
    pub exe_name: String,
    pub parent_pid: u32,
    pub start_time: u64,
}

pub(super) fn update_processes(processes: &mut HashMap<u32, ProcessInfo>, event: &GuardEvent) {
    match event {
        GuardEvent::ProcessStarted {
            pid,
            parent_pid,
            image_path,
            exe_name,
            start_time,
        } => {
            processes.insert(
                *pid,
                ProcessInfo {
                    image_path: nt_path_to_win32(image_path),
                    exe_name: exe_name.clone(),
                    parent_pid: *parent_pid,
                    start_time: *start_time,
                },
            );
        }
        GuardEvent::ProcessStopped { pid, start_time } => {
            if processes
                .get(pid)
                .is_some_and(|process| *start_time == 0 || process.start_time == *start_time)
            {
                processes.remove(pid);
            }
        }
        GuardEvent::Subscribe | GuardEvent::SetGuardEnabled { .. } => {}
    }
}

pub(super) fn best_candidate(
    processes: &HashMap<u32, ProcessInfo>,
    known: &KnownGames,
    foreground: Option<(u32, bool)>,
) -> Option<(u32, String)> {
    let mut best: Option<(u32, String, u32)> = None;
    for (pid, process) in processes {
        if *pid <= 4 {
            continue;
        }
        let normalized = ProtectedList::normalize_name(&process.exe_name);
        if ProtectedList::is_protected_exe(&normalized, None, Some(*pid), &ProtectedContext::default())
        {
            continue;
        }
        let mut signals = DetectionSignals {
            in_discovered_library: known
                .is_discovered_exe(&process.exe_name, Some(&process.image_path)),
            anti_cheat_active: anti_cheat_related(*pid, processes),
            fullscreen_d3d: foreground == Some((*pid, true)),
            graphics_dll_loaded: false,
            user_manual_exe: known.is_manual_exe(&process.exe_name),
        };
        let threshold = known.activation_threshold.max(1);
        let base_score = signals.score();
        if base_score < threshold {
            // Graphics DLL inspection via Toolhelp is opt-in (disabled by default)
            // because it opens a snapshot on the candidate process.
            if !known.check_graphics_dll || base_score + 1 < threshold {
                continue;
            }
            signals.graphics_dll_loaded = graphics_dll_loaded(*pid);
        }
        let score = signals.score();
        if score < threshold {
            continue;
        }
        let is_better = best
            .as_ref()
            .is_none_or(|(best_pid, _, best_score)| score > *best_score || (score == *best_score && pid < best_pid));
        if is_better {
            best = Some((*pid, process.exe_name.clone(), score));
        }
    }
    best.map(|(pid, exe, _)| (pid, exe))
}

/// Binds an anti-cheat process to the candidate through the same install
/// folder or the parent/child process tree shared by the kernel events.
fn anti_cheat_related(candidate_pid: u32, processes: &HashMap<u32, ProcessInfo>) -> bool {
    let Some(candidate) = processes.get(&candidate_pid) else {
        return false;
    };
    let candidate_dir = parent_dir(&candidate.image_path);
    processes.iter().any(|(pid, process)| {
        *pid != candidate_pid
            && is_anti_cheat(&process.exe_name)
            && ((candidate_dir.is_some() && candidate_dir == parent_dir(&process.image_path))
                || is_ancestor(*pid, candidate_pid, processes)
                || is_ancestor(candidate_pid, *pid, processes))
    })
}

fn parent_dir(path: &str) -> Option<String> {
    if path.trim().is_empty() {
        return None;
    }
    let normalized = ProtectedList::normalize_path(path);
    let (dir, _) = normalized.rsplit_once('/')?;
    (!dir.is_empty()).then(|| dir.to_owned())
}

fn is_ancestor(ancestor: u32, descendant: u32, processes: &HashMap<u32, ProcessInfo>) -> bool {
    let mut current = descendant;
    // Bounded walk so a corrupt/malformed parent chain cannot loop forever.
    for _ in 0..32 {
        let Some(process) = processes.get(&current) else {
            return false;
        };
        let parent = process.parent_pid;
        if parent == 0 || parent == current {
            return false;
        }
        if parent == ancestor {
            return true;
        }
        current = parent;
    }
    false
}

pub(super) fn foreground_state() -> Option<(u32, bool)> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let fullscreen = unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN);
    Some((pid, fullscreen))
}

fn is_anti_cheat(exe: &str) -> bool {
    const STEMS: &[&str] = &[
        "easyanticheat",
        "beservice",
        "bedaisy",
        "vgc",
        "vgk",
        "vgtray",
        "faceit",
        "eaanticheat",
        "gameguard",
        "npggsvc",
        "xigncode",
        "xxd-0",
        "javelin",
        "esea",
        "ricochet",
        "punkbuster",
        "pnkbstr",
        "equ8",
        "mhyprot",
        "hoyoprotect",
        "ace-base",
        "ace-game",
        "sguard",
        "wellbia",
        "nprotect",
    ];
    let normalized = ProtectedList::normalize_name(exe);
    STEMS.iter().any(|stem| normalized.starts_with(stem))
}

/// Checks whether a live process has a Direct3D/Vulkan runtime loaded.
pub(super) fn graphics_dll_loaded(pid: u32) -> bool {
    let Ok(snapshot) = (unsafe {
        CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)
    }) else {
        return false;
    };
    let mut entry = MODULEENTRY32W {
        dwSize: std::mem::size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    unsafe {
        if Module32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let name = String::from_utf16_lossy(&entry.szModule);
                if is_graphics_module(name.trim_end_matches('\0')) {
                    found = true;
                    break;
                }
                if Module32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

fn is_graphics_module(name: &str) -> bool {
    GRAPHICS_MODULES
        .iter()
        .any(|module| name.eq_ignore_ascii_case(module))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn process(path: &str, parent_pid: u32) -> ProcessInfo {
        ProcessInfo {
            image_path: path.into(),
            exe_name: path.rsplit(['\\', '/']).next().unwrap_or(path).into(),
            parent_pid,
            start_time: 1,
        }
    }

    #[test]
    fn stop_event_without_correlated_start_clears_the_pid_entry() {
        let mut processes = HashMap::from([(4242, process(r"C:\Games\Example\example.exe", 1))]);
        update_processes(
            &mut processes,
            &GuardEvent::ProcessStopped {
                pid: 4242,
                start_time: 0,
            },
        );
        assert!(!processes.contains_key(&4242));
    }

    #[test]
    fn discovered_library_game_requires_second_signal_by_default() {
        let processes = HashMap::from([(10, process(r"C:\Games\Example\example.exe", 1))]);
        let known = KnownGames {
            exe_names: HashSet::from([String::from("example")]),
            ..Default::default()
        };
        assert_eq!(best_candidate(&processes, &known, None), None);
        assert_eq!(
            best_candidate(&processes, &known, Some((10, true))),
            Some((10, String::from("example.exe")))
        );

        let single_signal = KnownGames {
            activation_threshold: 3,
            ..known
        };
        assert_eq!(
            best_candidate(&processes, &single_signal, None),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn unrelated_vgc_does_not_activate_a_fullscreen_non_game_exe() {
        let processes = HashMap::from([
            (10, process(r"C:\Tools\Editor\editor.exe", 1)),
            (
                20,
                process(r"C:\Program Files\Riot Vanguard\vgc.exe", 1),
            ),
        ]);
        assert_eq!(
            best_candidate(&processes, &KnownGames::default(), Some((10, true))),
            None
        );
    }

    #[test]
    fn anti_cheat_in_the_same_folder_binds_to_the_candidate() {
        let processes = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 1)),
            (
                20,
                process(r"C:\Games\Example\EasyAntiCheat_EOS.exe", 10),
            ),
        ]);
        assert_eq!(
            best_candidate(&processes, &KnownGames::default(), Some((10, true))),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn anti_cheat_parent_or_child_binds_through_the_process_tree() {
        let parent_anti_cheat = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 20)),
            (
                20,
                process(r"C:\Program Files\EasyAntiCheat\EasyAntiCheat.exe", 1),
            ),
        ]);
        assert_eq!(
            best_candidate(
                &parent_anti_cheat,
                &KnownGames::default(),
                Some((10, true))
            ),
            Some((10, String::from("example.exe")))
        );

        let child_anti_cheat = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 1)),
            (
                20,
                process(r"C:\Program Files\EasyAntiCheat\EasyAntiCheat.exe", 10),
            ),
        ]);
        assert_eq!(
            best_candidate(
                &child_anti_cheat,
                &KnownGames::default(),
                Some((10, true))
            ),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn graphics_module_names_match_case_insensitively() {
        assert!(is_graphics_module("d3d11.dll"));
        assert!(is_graphics_module("D3D12.DLL"));
        assert!(is_graphics_module("vulkan-1.dll"));
        assert!(!is_graphics_module("opengl32.dll"));
        assert!(!graphics_dll_loaded(u32::MAX));
    }
}
