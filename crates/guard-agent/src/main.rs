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

use detector::AgentStatus;
use library::{load_user_prefs, user_prefs_path};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;

/// A build/stage copy can never talk to the installed service (client
/// verification rejects executables outside the install directory) and
/// would squat the single-instance mutex/pipe, blocking the real agent.
/// Refuse to run an outside copy when an installed agent exists.
fn is_shadow_copy_of_installed_agent() -> bool {
    let Some(installed) = std::env::var_os("ProgramFiles").map(|dir| {
        std::path::PathBuf::from(dir)
            .join("RadialGuard")
            .join("guard-agent.exe")
    }) else {
        return false;
    };
    if !installed.is_file() {
        return false;
    }
    let Ok(current) = std::env::current_exe() else {
        return false;
    };
    !current
        .to_string_lossy()
        .eq_ignore_ascii_case(&installed.to_string_lossy())
}

fn main() {
    if is_shadow_copy_of_installed_agent() {
        return;
    }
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
    // The launcher UI owns the single visible tray icon and global hotkey;
    // the agent stays a headless session helper so there is never a second
    // app/tray presence. The loop blocks the main thread (bounded park so
    // a stray spurious wakeup can never end the agent) until `stop` is set.
    while !stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(std::time::Duration::from_secs(60));
    }
    stop.store(true, Ordering::Relaxed);
    handle.stop();
    let _ = pipe_server.join();
    let _ = context.join();

    // No agent means no event-driven detector; never leave Guard active
    // without a process that can turn it off when the game exits.
    let _ = pipe_client::send_request(radial_ipc::Request::Off);
    let _ = heartbeat.join();
}
