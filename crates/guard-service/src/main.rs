//! Windows Service entry point for `RadialGuard` (no tokio runtime).

mod actuators;
mod adaptive;
mod agent_context;
mod client_verify;
mod config;
mod engine;
mod event_hub;
mod events_pipe;
mod kernel_process;
mod paths;
mod pipe_server;
mod session_feed;
mod shutdown;
mod telemetry;

use engine::GuardEngine;
use event_hub::EventHub;
use kernel_process::KernelProcessHandle;
use paths::log_msg;
use shutdown::join_with_timeout;
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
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
    let handle_closed = Arc::new(Mutex::new(false));
    let handler_closed = Arc::clone(&handle_closed);

    // Register the control handler before Slow init/recovery so a Stop request
    // during startup is observed instead of being silently ignored.
    let status_handle = service_control_handler::register(SERVICE_NAME, move |ctl| match ctl {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            // Hold the lock across SetEvent so the shutdown path cannot
            // CloseHandle(stop_event) concurrently with a control callback.
            let closed = handler_closed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !*closed {
                unsafe {
                    let _ = SetEvent(HANDLE(stop_raw as *mut _));
                }
            }
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;

    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::StartPending,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 1,
        wait_hint: Duration::from_secs(30),
        process_id: None,
    })?;

    // Fail closed when writable Guard inputs are not owned by SYSTEM/Admins.
    let preflight = paths::GuardPaths::from_program_data();
    preflight
        .ensure_dir()
        .map_err(|e| format!("create data directory failed: {e}"))?;
    preflight.verify_secure_dir().map_err(|e| {
        log_msg(
            &preflight.log_file,
            &format!("REFUSING TO START with insecure data directory: {e}"),
        );
        e
    })?;
    preflight.verify_secure_input_files().map_err(|e| {
        log_msg(
            &preflight.log_file,
            &format!("REFUSING TO START with insecure Guard input: {e}"),
        );
        e
    })?;

    let engine = Arc::new(Mutex::new(GuardEngine::init_and_recover()));
    let (log_path, active_game_exe, off_signal, ping_target, game_ping_target) = {
        let g = engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            g.paths.log_file.clone(),
            g.active_game_exe_shared(),
            g.manual_off_signal(),
            g.cfg.ping_target_v4(),
            g.cfg.game_ping_target_v4(),
        )
    };

    if unsafe { WaitForSingleObject(stop_event, 0) }.0 == WAIT_OBJECT_0.0 {
        let errs = engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .rollback_for_service_stop();
        if !errs.is_empty() {
            log_msg(
                &log_path,
                &format!("Stop-during-start rollback errors: {}", errs.join("; ")),
            );
        }
        log_msg(&log_path, "RadialGuard service stopped during startup");
        {
            let mut closed = handle_closed
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            unsafe {
                let _ = CloseHandle(stop_event);
            }
            *closed = true;
        }
        status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;
        return Ok(());
    }

    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    let session_feed = session_feed::SessionFeed::shared();
    let telem = telemetry::TelemetryHandle::start(
        log_path.clone(),
        active_game_exe,
        ping_target,
        game_ping_target,
        Arc::clone(&session_feed),
    );
    engine
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_telemetry(telem.control());
    let etw_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let event_hub = EventHub::default();
    let kernel_process =
        KernelProcessHandle::start(log_path.clone(), event_hub.clone(), Arc::clone(&etw_error));
    let events_pipe_handle = events_pipe::spawn(
        engine.clone(),
        event_hub,
        kernel_process.control(),
        stop_event,
    );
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
            let errors = {
                let mut engine = watchdog_engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                engine.adaptive_tick();
                engine.rollback_after_agent_disconnect()
            };
            if !errors.is_empty() {
                log_msg(
                    &watchdog_log,
                    &format!("Agent-disconnect rollback warnings: {}", errors.join("; ")),
                );
            }
        }
    });

    log_msg(&log_path, "RadialGuard service RUNNING");
    pipe_server::run_pipe_loop(
        engine.clone(),
        stop_event,
        off_signal,
        etw_error,
        session_feed,
    );
    // BUG-002: report StopPending FIRST, before any join. The previous
    // order reported it only after unbounded joins, so SCM could declare
    // the service hung (and kill it mid-rollback) before ever learning a
    // stop was in progress. A status-report failure must never skip the
    // rollback, so it is logged instead of propagated with `?`.
    let report_stop_pending = |checkpoint: u32| {
        if let Err(e) = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::StopPending,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint,
            wait_hint: Duration::from_secs(30),
            process_id: None,
        }) {
            log_msg(
                &log_path,
                &format!("failed to report StopPending (checkpoint {checkpoint}): {e}"),
            );
        }
    };
    report_stop_pending(1);

    watchdog_stop.store(true, Ordering::Relaxed);
    let _ = join_with_timeout(watchdog, Duration::from_secs(10));
    let events_joined = join_with_timeout(events_pipe_handle, Duration::from_secs(10));

    // Roll back BEFORE stopping telemetry/kernel-process: rollback does
    // not depend on them (it only signals telemetry off), and guaranteeing
    // it runs even if a later stop hangs preserves recovery.
    report_stop_pending(2);
    let errs = engine
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .rollback_for_service_stop();
    if !errs.is_empty() {
        log_msg(
            &log_path,
            &format!("Stop rollback errors: {}", errs.join("; ")),
        );
    }
    telem.stop();
    kernel_process.stop();
    log_msg(&log_path, "RadialGuard service STOPPED");

    status_handle.set_service_status(ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;
    if events_joined {
        let mut closed = handle_closed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        unsafe {
            let _ = CloseHandle(stop_event);
        }
        *closed = true;
    }
    Ok(())
}
