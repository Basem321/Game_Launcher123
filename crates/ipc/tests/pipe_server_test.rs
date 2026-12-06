#![cfg(windows)]

use radial_ipc::pipe_server::{
    build_user_pipe_sddl, connect_overlapped, create_overlapped_pipe, current_user_sid,
    open_pipe_client, run_overlapped_accept_loop, OverlappedPipeStream,
};
use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, MAX_FRAME_BYTES};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Pipes::DisconnectNamedPipe;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

#[test]
fn sddl_grants_explicit_rw_without_append_or_dac_and_blocks_extra_user_instances() {
    let sid = current_user_sid().unwrap();
    let sddl = build_user_pipe_sddl(Some(&sid));
    assert!(sddl.contains(&format!("(A;;0x00120183;;;{sid})")));
    assert!(!sddl.contains(&format!("(A;;GA;;;{sid})")));
    assert!(!sddl.contains(&format!("(A;;GRGW;;;{sid})")));

    let pipe_name = format!(r"\\.\pipe\RadialIpcSddlTest_{}", std::process::id());
    let pipe = create_overlapped_pipe(&pipe_name, &sddl, true, 4, MAX_FRAME_BYTES as u32).unwrap();
    let pipe_raw = pipe.0 as usize;
    let stop_event = unsafe { CreateEventW(None, true, false, None) }.unwrap();
    let stop_raw = stop_event.0 as usize;
    let pipe_event = unsafe { CreateEventW(None, true, false, None) }.unwrap();
    let pe_raw = pipe_event.0 as usize;

    // A non-admin user must NOT be able to create a second instance of this pipe.
    assert!(create_overlapped_pipe(&pipe_name, &sddl, false, 4, MAX_FRAME_BYTES as u32).is_err());

    let server = std::thread::spawn(move || {
        let pipe = HANDLE(pipe_raw as *mut _);
        let stop = HANDLE(stop_raw as *mut _);
        let pe = HANDLE(pe_raw as *mut _);
        assert!(connect_overlapped(pipe, pe, stop));
        let mut stream = OverlappedPipeStream::new(pipe, stop, 2_000).unwrap();
        let env: RequestEnvelope = read_frame(&mut stream).unwrap();
        assert_eq!(env.kind, Request::Status);
        write_frame(
            &mut stream,
            &Response::Ack {
                message: "ok".into(),
            },
        )
        .unwrap();
        let _ = stream.read(&mut [0u8; 1]);
        unsafe {
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
            let _ = CloseHandle(pe);
        }
    });

    let mut client =
        open_pipe_client(&pipe_name).expect("client with 0x00120183 SDDL must connect");
    write_frame(&mut client, &RequestEnvelope::new(Request::Status)).unwrap();
    let resp: Response = read_frame(&mut client).unwrap();
    assert_eq!(
        resp,
        Response::Ack {
            message: "ok".into()
        }
    );
    drop(client);

    server.join().unwrap();
    unsafe {
        let _ = CloseHandle(stop_event);
    }
}

#[test]
fn pipe_server_handles_concurrent_clients_slow_client_and_squat_retry() {
    let sid = current_user_sid().unwrap();
    // Simulate SYSTEM/Admin pipe owner so the test process can spawn multiple instances.
    let sddl = format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{sid})");
    let pipe_name = format!(r"\\.\pipe\RadialIpcMultiTest_{}", std::process::id());

    // Squat the pipe name first with FILE_FLAG_FIRST_PIPE_INSTANCE so initial create fails, then release it.
    let squat = create_overlapped_pipe(&pipe_name, &sddl, true, 4, 4096).unwrap();
    let squat_raw = squat.0 as usize;
    let stop_event = unsafe { CreateEventW(None, true, false, None) }.unwrap();
    let stop_raw = stop_event.0 as usize;

    let served = Arc::new(AtomicUsize::new(0));
    let served_srv = Arc::clone(&served);
    let create_errors = Arc::new(AtomicUsize::new(0));
    let errs_srv = Arc::clone(&create_errors);
    let name_srv = pipe_name.clone();
    let sddl_srv = sddl.clone();

    let server = std::thread::spawn(move || {
        run_overlapped_accept_loop(
            &name_srv,
            &sddl_srv,
            4,
            MAX_FRAME_BYTES as u32,
            HANDLE(stop_raw as *mut _),
            move |_| {
                errs_srv.fetch_add(1, Ordering::Relaxed);
            },
            move |pipe, stop| {
                let mut stream = OverlappedPipeStream::new(pipe, stop, 300).unwrap();
                if read_frame::<_, RequestEnvelope>(&mut stream).is_ok() {
                    served_srv.fetch_add(1, Ordering::Relaxed);
                    let _ = write_frame(
                        &mut stream,
                        &Response::Ack {
                            message: "ok".into(),
                        },
                    );
                    let _ = stream.read(&mut [0u8; 1]);
                }
            },
        );
    });

    // Wait briefly so the server hits the squat error at least once, then release the squat pipe.
    std::thread::sleep(Duration::from_millis(150));
    unsafe {
        let h = HANDLE(squat_raw as *mut _);
        let _ = DisconnectNamedPipe(h);
        let _ = CloseHandle(h);
    }

    // Connect a slow/stalled client (does not write anything) and two active clients concurrently.
    let mut stalled = None;
    for _ in 0..40 {
        if let Ok(f) = open_pipe_client(&pipe_name) {
            stalled = Some(f);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _stalled = stalled.expect("pipe server must recover after squat is released");

    let open_retry = |name: &str| {
        for _ in 0..40 {
            if let Ok(f) = open_pipe_client(name) {
                return f;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        open_pipe_client(name).unwrap()
    };

    let c1_name = pipe_name.clone();
    let c1 = std::thread::spawn(move || {
        let mut f = open_retry(&c1_name);
        write_frame(&mut f, &RequestEnvelope::new(Request::Status)).unwrap();
        let resp: Response = read_frame(&mut f).unwrap();
        assert_eq!(
            resp,
            Response::Ack {
                message: "ok".into()
            }
        );
    });
    let c2_name = pipe_name.clone();
    let c2 = std::thread::spawn(move || {
        let mut f = open_retry(&c2_name);
        write_frame(&mut f, &RequestEnvelope::new(Request::Status)).unwrap();
        let resp: Response = read_frame(&mut f).unwrap();
        assert_eq!(
            resp,
            Response::Ack {
                message: "ok".into()
            }
        );
    });

    c1.join().unwrap();
    c2.join().unwrap();
    assert!(create_errors.load(Ordering::Relaxed) >= 1);
    assert_eq!(served.load(Ordering::Relaxed), 2);

    // Stopping while the stalled client is connected must return promptly.
    let stop_start = Instant::now();
    unsafe {
        let _ = SetEvent(stop_event);
    }
    drop(_stalled);
    server.join().unwrap();
    assert!(stop_start.elapsed() < Duration::from_secs(2));
    unsafe {
        let _ = CloseHandle(stop_event);
    }
}
