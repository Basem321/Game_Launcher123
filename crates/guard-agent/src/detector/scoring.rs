use crate::library::KnownGames;
use crate::scorer::{DetectionSignals, ACTIVATION_THRESHOLD};
use radial_core::guard::{ProtectedContext, ProtectedList};
use radial_ipc::GuardEvent;
use std::collections::HashMap;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Debug, Clone)]
pub(super) struct ProcessInfo {
    pub image_path: String,
    pub exe_name: String,
    pub start_time: u64,
}

pub(super) fn update_processes(processes: &mut HashMap<u32, ProcessInfo>, event: &GuardEvent) {
    match event {
        GuardEvent::ProcessStarted { pid, image_path, exe_name, start_time } => {
            processes.insert(*pid, ProcessInfo {
                image_path: image_path.clone(),
                exe_name: exe_name.clone(),
                start_time: *start_time,
            });
        }
        GuardEvent::ProcessStopped { pid, start_time } => {
            if processes.get(pid).is_some_and(|process| *start_time == 0 || process.start_time == *start_time) {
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
    let anti_cheat_active = processes.values().any(|process| is_anti_cheat(&process.exe_name));
    let protected = ProtectedContext::default();
    processes.iter().filter_map(|(pid, process)| {
        if *pid <= 4 {
            return None;
        }
        let normalized = ProtectedList::normalize_name(&process.exe_name);
        if ProtectedList::is_protected_exe(&normalized, None, Some(*pid), &protected) {
            return None;
        }
        let signals = DetectionSignals {
            in_discovered_library: known.is_discovered_exe(&process.exe_name, Some(&process.image_path)),
            anti_cheat_active,
            fullscreen_d3d: foreground == Some((*pid, true)),
            graphics_dll_loaded: false,
            user_manual_exe: known.is_manual_exe(&process.exe_name),
        };
        (signals.score() >= ACTIVATION_THRESHOLD).then(|| (*pid, process.exe_name.clone()))
    }).max_by_key(|(pid, _)| {
        let process = &processes[pid];
        (if known.is_manual_exe(&process.exe_name) { 5 } else { 0 })
            + (if known.is_discovered_exe(&process.exe_name, Some(&process.image_path)) { 3 } else { 0 })
            + (if anti_cheat_active { 3 } else { 0 })
            + (if foreground == Some((*pid, true)) { 2 } else { 0 })
    })
}

pub(super) fn foreground_state() -> Option<(u32, bool)> {
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)); }
    if pid == 0 {
        return None;
    }
    let fullscreen = unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN);
    Some((pid, fullscreen))
}

fn is_anti_cheat(exe: &str) -> bool {
    const STEMS: &[&str] = &[
        "easyanticheat", "beservice", "bedaisy", "vgc", "vgk", "vgtray", "faceit",
        "eaanticheat", "gameguard", "npggsvc", "xigncode", "xxd-0", "javelin",
        "esea", "ricochet", "punkbuster", "pnkbstr", "equ8", "mhyprot",
        "hoyoprotect", "ace-base", "ace-game", "sguard", "wellbia", "nprotect",
    ];
    let normalized = ProtectedList::normalize_name(exe);
    STEMS.iter().any(|stem| normalized.starts_with(stem))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_event_without_correlated_start_clears_the_pid_entry() {
        let mut processes = HashMap::from([(4242, ProcessInfo {
            image_path: r"C:\Games\Example\example.exe".into(),
            exe_name: "example.exe".into(),
            start_time: 123_456,
        })]);
        update_processes(&mut processes, &GuardEvent::ProcessStopped {
            pid: 4242,
            start_time: 0,
        });
        assert!(!processes.contains_key(&4242));
    }
}
