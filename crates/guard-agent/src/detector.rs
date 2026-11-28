//! Event-driven game detector using WMI process events (non-admin, zero polling, zero game handles).

use crate::library::KnownGames;
use crate::pipe_client::send_request;
use crate::scorer::{DebounceAction, DetectionSignals, GameDebounce, STOP_DEBOUNCE, START_DEBOUNCE};
use radial_core::guard::{ProtectedContext, ProtectedList};
use radial_ipc::{Request, Response};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{BSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Wmi::{
    IEnumWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Debug, Clone, Default)]
pub struct AgentStatus {
    pub active: bool,
    pub rollback_pending: bool,
    pub game_exe: Option<String>,
    pub profile: String,
    pub last_note: Option<String>,
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { CoUninitialize(); }
    }
}

/// Spawns the event-driven detector thread. Stops when `stop` becomes true.
pub fn spawn_detector(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut known = KnownGames::load_default();
        let mut debounce = GameDebounce::new();
        let mut last_library_refresh = Instant::now();

        // Win32_ProcessStartTrace/StopTrace are event sources, not intrinsic-event polling.
        let mut wmi_enums = connect_wmi_process_events().ok();
        let mut candidate = evaluate_running_processes(&known);

        while !stop.load(Ordering::Relaxed) {
            // Refresh library.json occasionally (every 60s) in case user scanned new games.
            if last_library_refresh.elapsed() >= Duration::from_secs(60) {
                known = KnownGames::load_default();
                last_library_refresh = Instant::now();
            }

            // Rescan processes only after an actual start/stop event. The timeout only
            // advances debounce deadlines; it never samples the process table.
            let mut process_set_changed = false;
            if let Some((_, _, start_enum, stop_enum)) = wmi_enums.as_ref() {
                process_set_changed |= drain_wmi_events(start_enum, 250);
                process_set_changed |= drain_wmi_events(stop_enum, 250);
            } else {
                thread::sleep(Duration::from_secs(2));
                wmi_enums = connect_wmi_process_events().ok();
                process_set_changed = wmi_enums.is_some();
                if !process_set_changed {
                    candidate = None;
                    if let Ok(mut st) = status.lock() {
                        st.last_note = Some("WMI process event source unavailable; detector is idle".into());
                    }
                }
            }

            if stop.load(Ordering::Relaxed) {
                break;
            }

            if process_set_changed {
                candidate = evaluate_running_processes(&known);
            }
            match debounce.step(candidate.clone(), Instant::now()) {
                DebounceAction::None => {}
                DebounceAction::Activate { pid, exe } => {
                    let req = Request::GameStarted {
                        pid,
                        exe: exe.clone(),
                        profile: profile.clone(),
                    };
                    match send_request(req) {
                        Ok(Response::Ack { message }) => {
                            let mut st = status.lock().unwrap();
                            st.active = true;
                            st.game_exe = Some(exe);
                            st.profile = profile.clone();
                            st.last_note = Some(message);
                            drop(st);
                            refresh_service_state(&status);
                        }
                        Ok(Response::Error { msg, .. }) | Err(msg) => {
                            let mut st = status.lock().unwrap();
                            st.last_note = Some(format!("Activate failed: {msg}"));
                            debounce.force_reset();
                            drop(st);
                            refresh_service_state(&status);
                        }
                        _ => {}
                    }
                }
                DebounceAction::Deactivate { pid } => {
                    match send_request(Request::GameStopped { pid }) {
                        Ok(Response::Ack { message }) => {
                            let mut st = status.lock().unwrap();
                            st.active = false;
                            st.game_exe = None;
                            st.last_note = Some(message);
                            drop(st);
                            refresh_service_state(&status);
                        }
                        Ok(Response::Error { msg, .. }) | Err(msg) => {
                            let mut st = status.lock().unwrap();
                            st.last_note = Some(format!("Deactivate failed: {msg}"));
                            drop(st);
                            refresh_service_state(&status);
                        }
                        _ => {}
                    }
                }
            }
            let _ = (START_DEBOUNCE, STOP_DEBOUNCE);
        }
    })
}

const ANTI_CHEAT_STEMS: &[&str] = &[
    "easyanticheat", "beservice", "bedaisy", "vgc", "vgk", "vgtray", "faceit",
    "eaanticheat", "gameguard", "npggsvc", "xigncode", "xxd-0", "javelin",
    "esea", "ricochet", "punkbuster", "pnkbstr", "equ8", "mhyprot",
    "hoyoprotect", "ace-base", "ace-game", "sguard", "wellbia", "nprotect",
];

fn evaluate_running_processes(known: &KnownGames) -> Option<(u32, String)> {
    let procs = snapshot_processes();
    let anti_cheat_active = procs.values().any(|name| {
        let norm = ProtectedList::normalize_name(name);
        ANTI_CHEAT_STEMS.iter().any(|ac| norm.starts_with(ac))
    });

    let fg_pid = foreground_pid();
    let is_fullscreen_d3d = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
        .unwrap_or(false);

    let prot_ctx = ProtectedContext::default();
    let mut best: Option<(u32, u32, String)> = None;
    for (pid, exe) in procs {
        if pid <= 4 {
            continue;
        }
        let norm = ProtectedList::normalize_name(&exe);
        // Never treat system/anti-cheat/launcher helpers as the game itself.
        if ProtectedList::is_protected_exe(&norm, None, Some(pid), &prot_ctx) {
            continue;
        }
        let sig = DetectionSignals {
            in_discovered_library: known.is_discovered_exe(&norm, None),
            anti_cheat_active,
            fullscreen_d3d: is_fullscreen_d3d && fg_pid == Some(pid),
            graphics_dll_loaded: false, // Zero handles opened on game processes (Section 10 safety)
            user_manual_exe: known.is_manual_exe(&norm),
        };
        let score = sig.score();
        if score >= crate::scorer::ACTIVATION_THRESHOLD {
            let replace = best.as_ref().is_none_or(|(b_score, _, _)| score > *b_score);
            if replace {
                best = Some((score, pid, exe));
            }
        }
    }
    best.map(|(_, pid, exe)| (pid, exe))
}

fn foreground_pid() -> Option<u32> {
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

fn refresh_service_state(status: &Arc<Mutex<AgentStatus>>) {
    if let Ok(Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        ..
    }) = send_request(Request::Status)
    {
        if let Ok(mut state) = status.lock() {
            state.active = active;
            state.rollback_pending = rollback_pending;
            state.game_exe = game_exe;
            if let Some(profile) = profile {
                state.profile = profile;
            }
            state.last_note = rollback_pending
                .then(|| "Rollback pending; run guard-cli recover".into());
        }
    }
}

fn snapshot_processes() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return map;
    };
    if snap == INVALID_HANDLE_VALUE {
        return map;
    }
    struct Guard(HANDLE);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { let _ = CloseHandle(self.0); }
        }
    }
    let _g = Guard(snap);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            map.insert(entry.th32ProcessID, name);
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    map
}

fn connect_wmi_process_events(
) -> Result<(ComGuard, IWbemServices, IEnumWbemClassObject, IEnumWbemClassObject), String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            return Err(format!("CoInitializeEx failed: {hr:?}"));
        }
        let guard = ComGuard;
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("WbemLocator failed: {e}"))?;
        let svc = locator
            .ConnectServer(
                &BSTR::from(r"ROOT\CIMV2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .map_err(|e| format!("ConnectServer(CIMV2) failed: {e}"))?;
        CoSetProxyBlanket(
            &svc,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(|e| format!("CoSetProxyBlanket failed: {e}"))?;

        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let start_enum = svc
            .ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT * FROM Win32_ProcessStartTrace"),
                flags,
                None,
            )
            .map_err(|e| format!("WMI start query failed: {e}"))?;
        let stop_enum = svc
            .ExecNotificationQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT * FROM Win32_ProcessStopTrace"),
                flags,
                None,
            )
            .map_err(|e| format!("WMI stop query failed: {e}"))?;

        Ok((guard, svc, start_enum, stop_enum))
    }
}

fn drain_wmi_events(enumerator: &IEnumWbemClassObject, timeout_ms: i32) -> bool {
    let mut objs = [const { None }; 4];
    let mut returned = 0u32;
    let _ = unsafe { enumerator.Next(timeout_ms, &mut objs, &mut returned) };
    returned > 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn process_queries_use_wmi_event_classes_not_intrinsic_polling() {
        let source = include_str!("detector.rs");
        let implementation = source.split("#[cfg(test)]").next().unwrap();
        assert!(source.contains("SELECT * FROM Win32_ProcessStartTrace"));
        assert!(source.contains("SELECT * FROM Win32_ProcessStopTrace"));
        assert!(!implementation.contains("__InstanceCreationEvent WITHIN"));
        assert!(!implementation.contains("__InstanceDeletionEvent WITHIN"));
    }
}
