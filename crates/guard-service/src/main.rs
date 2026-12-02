//! Windows Service entry point for `RadialGuard` (no tokio runtime).

mod actuators;
mod config;
mod engine;
mod event_hub;
mod events_pipe;
mod kernel_process;
mod paths;
mod pipe_server;
mod telemetry;

use engine::GuardEngine;
use event_hub::EventHub;
use kernel_process::KernelProcessHandle;
use paths::log_msg;
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
    ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

const SERVICE_NAME: &str = "RadialGuard";

define_windows_service!(ffi_service_main, service_main);

fn main() {
    if let Err(e) = service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        eprintln!("Failed to start {SERVICE_NAME} dispatcher: {e}");
        std::process::exit(1);
    }
}

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = run_service() {
        let p = paths::GuardPaths::from_program_data();
        log_msg(&p.log_file, &format!("Fatal service error: {e}"));
    }
}

fn run_service() -> Result<(), Box<dyn std::error::Error>> {
    let stop_event: HANDLE = unsafe { CreateEventW(None, true, false, None)? };
    let stop_raw = stop_event.0 as usize;

    let engine = Arc::new(Mutex::new(GuardEngine::init_and_recover()));
    let (log_path, active_game_exe) = {
        let g = engine.lock().unwrap();
        (g.paths.log_file.clone(), g.active_game_exe_shared())
    };
    let status_handle = service_control_handler::register(SERVICE_NAME, move |ctl| match ctl {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            unsafe { let _ = SetEvent(HANDLE(stop_raw as *mut _)); }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;

    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    let telem = telemetry::TelemetryHandle::start(log_path.clone(), active_game_exe);
    engine.lock().unwrap().set_telemetry(telem.control());
    let event_hub = EventHub::default();
    let kernel_process = KernelProcessHandle::start(log_path.clone(), event_hub.clone());
    let _events_pipe = events_pipe::spawn(engine.clone(), event_hub, kernel_process.control());
    let watchdog_stop = Arc::new(AtomicBool::new(false));
    let watchdog_engine = Arc::clone(&engine);
    let watchdog_flag = Arc::clone(&watchdog_stop);
    let watchdog_log = log_path.clone();
    let watchdog = thread::spawn(move || {
        while !watchdog_flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_secs(5));
            if watchdog_flag.load(Ordering::Relaxed) {
                break;
            }
            let errors = watchdog_engine
                .lock()
                .unwrap()
                .rollback_after_agent_disconnect();
            if !errors.is_empty() {
                log_msg(
                    &watchdog_log,
                    &format!("Agent-disconnect rollback warnings: {}", errors.join("; ")),
                );
            }
        }
    });

    log_msg(&log_path, "RadialGuard service RUNNING");
    pipe_server::run_pipe_loop(engine.clone(), stop_event);
    watchdog_stop.store(true, Ordering::Relaxed);
    let _ = watchdog.join();
    telem.stop();
    kernel_process.stop();

    // Ensure any active session is cleanly rolled back on service stop/shutdown.
    let errs = engine.lock().unwrap().rollback_for_service_stop();
    if !errs.is_empty() {
        log_msg(&log_path, &format!("Stop rollback errors: {}", errs.join("; ")));
    }
    log_msg(&log_path, "RadialGuard service STOPPED");

    unsafe { let _ = CloseHandle(stop_event); }

    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;
    Ok(())
}
