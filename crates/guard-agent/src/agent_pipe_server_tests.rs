use super::{enforce_configured_profile, is_client_allowed};
use radial_ipc::Request;

#[test]
fn agent_relays_only_user_facing_requests() {
    assert!(is_client_allowed(&Request::Status));
    assert!(is_client_allowed(&Request::GetMetrics));
    assert!(is_client_allowed(&Request::Off));
    assert!(is_client_allowed(&Request::DryRun {
        profile: "balanced".into()
    }));
    assert!(is_client_allowed(&Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into()
    }));
    assert!(is_client_allowed(&Request::ProtectApp {
        exe: "sync.exe".into()
    }));
    assert!(is_client_allowed(&Request::RestoreOffender {
        id: "adaptive-1".into()
    }));

    assert!(!is_client_allowed(&Request::Recover));
    assert!(!is_client_allowed(&Request::RecoverForceClear));
    assert!(!is_client_allowed(&Request::AddUserProtected {
        exe: "game.exe".into()
    }));
    assert!(!is_client_allowed(&Request::AddUserThrottle {
        exe: "game.exe".into(),
        kbps: 64
    }));
    assert!(!is_client_allowed(&Request::AgentHeartbeat));
    assert!(!is_client_allowed(&Request::SessionContext {
        active_audio_pids: vec![120],
        foreground_pid: Some(9988)
    }));
}

#[test]
fn response_survives_until_client_reads_and_closes() {
    use super::finish_client;
    use radial_ipc::pipe_server::{
        build_user_pipe_sddl, connect_overlapped, create_overlapped_pipe, current_user_sid,
        open_pipe_client, OverlappedPipeStream,
    };
    use radial_ipc::{read_frame, write_frame, RequestEnvelope, Response, MAX_FRAME_BYTES};
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Pipes::DisconnectNamedPipe;
    use windows::Win32::System::Threading::CreateEventW;

    let sid = current_user_sid().unwrap();
    let sddl = build_user_pipe_sddl(Some(&sid));
    let pipe_name = format!(r"\\.\pipe\RadialGuardAgentPipeTest_{}", std::process::id());
    let pipe = create_overlapped_pipe(&pipe_name, &sddl, true, 1, MAX_FRAME_BYTES as u32).unwrap();
    let stop_event = unsafe { CreateEventW(None, true, false, None) }.unwrap();
    let pipe_event = unsafe { CreateEventW(None, true, false, None) }.unwrap();
    let pipe_raw = pipe.0 as usize;
    let stop_raw = stop_event.0 as usize;
    let event_raw = pipe_event.0 as usize;
    let server = std::thread::spawn(move || {
        let pipe = HANDLE(pipe_raw as *mut _);
        let stop = HANDLE(stop_raw as *mut _);
        let event = HANDLE(event_raw as *mut _);
        assert!(connect_overlapped(pipe, event, stop));
        let mut stream = OverlappedPipeStream::new(pipe, stop, 2_000).unwrap();
        let env: RequestEnvelope = read_frame(&mut stream).unwrap();
        assert_eq!(env.kind, Request::Status);
        finish_client(
            &mut stream,
            &Response::Ack {
                message: "ok".into(),
            },
        );
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
            let _ = CloseHandle(event);
            let _ = CloseHandle(stop);
        }
    });
    let mut client = None;
    for _ in 0..40 {
        if let Ok(opened) = open_pipe_client(&pipe_name) {
            client = Some(opened);
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let mut client = client.expect("client must connect to test pipe");
    write_frame(&mut client, &RequestEnvelope::new(Request::Status)).unwrap();
    // A slow client must still receive the whole response: the server
    // waits for it to close instead of discarding unread pipe data.
    std::thread::sleep(Duration::from_millis(150));
    let response: Response = read_frame(&mut client).unwrap();
    assert_eq!(
        response,
        Response::Ack {
            message: "ok".into()
        }
    );
    drop(client);
    server.join().unwrap();
}

#[test]
fn launcher_profile_is_overridden_by_the_agent_configuration() {
    let request = Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into(),
    };
    assert_eq!(
        enforce_configured_profile(request, "aggressive"),
        Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "aggressive".into(),
        }
    );
}
