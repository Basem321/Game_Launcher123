//! Radial Guard user-session agent: event-driven detector + tray + global hotkey.
#![windows_subsystem = "windows"]

mod agent_pipe_server;
mod detector;
mod library;
mod nt_path;
mod pipe_client;
mod scorer;
mod scorer_debounce;
mod session_report;
mod tray;

use detector::AgentStatus;
use library::{load_user_prefs, user_prefs_path};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

fn main() {
    // BUG-021: fail closed — a mutex that cannot be created must not
    // silently allow a second agent. The handle is also kept alive for
    // the whole process (it was previously dropped at the end of the
    // `if let`, releasing the mutex immediately).
    let _mutex_guard =
        match unsafe { CreateMutexW(None, false, w!("Local\\RadialGuardAgentMutex")) } {
            Ok(handle) => {
                if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    return;
                }
                handle
            }
            Err(error) => {
                eprintln!(
                    "guard-agent: CreateMutexW failed ({error}); refusing to run a duplicate agent"
                );
                return;
            }
        };

    let profile = user_prefs_path()
        .map(|p| load_user_prefs(&p))
        .and_then(|prefs| prefs.profile)
        .unwrap_or_else(|| String::from("balanced"));

    let stop = Arc::new(AtomicBool::new(false));
    let status = Arc::new(Mutex::new(AgentStatus {
        profile: profile.clone(),
        ..Default::default()
    }));

    let pipe_server = agent_pipe_server::spawn(Arc::clone(&stop), Arc::clone(&status));
    let heartbeat = pipe_client::spawn_heartbeat(Arc::clone(&stop));
    let handle = detector::spawn_detector(Arc::clone(&stop), Arc::clone(&status), profile.clone());
    let context = session_report::spawn(Arc::clone(&stop));
    let _ = tray::run_tray(status, profile);
    stop.store(true, Ordering::Relaxed);
    handle.stop();
    let _ = pipe_server.join();
    let _ = context.join();

    // No agent means no event-driven detector; never leave Guard active
    // without a process that can turn it off when the game exits.
    let _ = pipe_client::send_request(radial_ipc::Request::Off);
    let _ = heartbeat.join();
}
