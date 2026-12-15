use super::send_to_agent_with_pipe;
use radial_ipc::Request;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};

#[test]
fn missing_agent_pipe_fails_promptly() {
    let started = Instant::now();
    let err = send_to_agent_with_pipe(
        r"\\.\pipe\RadialGuardMissingTestPipe",
        Request::Status,
        Duration::from_millis(500),
    )
    .unwrap_err();
    assert!(err.contains("unavailable"), "unexpected error: {err}");
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn agent_pipe_errors_are_retryable_after_spawn() {
    assert!(super::agent_pipe_error(
        "agent pipe unavailable: The system cannot find the file specified. (0x80070002)"
    ));
    assert!(super::agent_pipe_error("agent pipe unavailable: pipe busy"));
    assert!(super::agent_pipe_error(
        "agent pipe read failed: pipe I/O failed: No process is on the other end of the pipe. (0x800700E9)"
    ));
    assert!(super::agent_pipe_error("agent pipe write failed: x"));
    assert!(!super::agent_pipe_error("unrelated error"));
}

#[test]
fn agent_candidates_end_with_guard_agent_exe() {
    for candidate in super::agent_exe_candidates() {
        assert_eq!(
            candidate.file_name().and_then(|n| n.to_str()),
            Some("guard-agent.exe")
        );
    }
}

#[test]
fn stalled_agent_pipe_times_out_within_budget() {
    let pipe_name = format!(r"\\.\pipe\RadialGuardTimeoutTest_{}", std::process::id());
    let wide: Vec<u16> = OsStr::new(&pipe_name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        )
    };
    assert_ne!(pipe, INVALID_HANDLE_VALUE);
    let pipe_raw = pipe.0 as usize;
    let server = std::thread::spawn(move || {
        let handle = windows::Win32::Foundation::HANDLE(pipe_raw as *mut std::ffi::c_void);
        let _ = match unsafe { ConnectNamedPipe(handle, None) } {
            Ok(()) => true,
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
            Err(_) => false,
        };
        std::thread::sleep(Duration::from_millis(750));
        unsafe {
            let _ = DisconnectNamedPipe(handle);
            let _ = CloseHandle(handle);
        }
    });

    let started = Instant::now();
    let err = send_to_agent_with_pipe(&pipe_name, Request::Status, Duration::from_millis(200))
        .unwrap_err();
    let elapsed = started.elapsed();
    assert!(err.contains("timed out"), "unexpected error: {err}");
    assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
    let _ = server.join();
}
