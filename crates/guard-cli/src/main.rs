//! Small CLI client (`on`, `off`, `status`, `dry-run`) talking to `RadialGuard` over Named Pipe.

mod cli_args;
use cli_args::{parse_args, print_usage};

use radial_ipc::pipe_server::{open_pipe_client, OverlappedPipeStream};
use radial_ipc::{read_frame, write_frame, RequestEnvelope, Response, PIPE_NAME};
use std::os::windows::io::IntoRawHandle;
use std::process;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::CreateEventW;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json_output = args.first().is_some_and(|arg| arg == "status-json");
    let req = match parse_args(&args) {
        Ok(r) => r,
        Err(msg) => {
            eprintln!("{msg}\n");
            print_usage();
            process::exit(2);
        }
    };

    let pipe = match open_pipe_client(PIPE_NAME) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Failed to connect to {PIPE_NAME}: {e}");
            eprintln!("Ensure the RadialGuard service is installed and running.");
            process::exit(1);
        }
    };
    // BUG-044: bounded overlapped I/O â€” a service that accepts the
    // connection but never replies must not hang the CLI forever.
    let stop_event = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(event) => event,
        Err(e) => {
            eprintln!("CreateEventW failed: {e}");
            process::exit(1);
        }
    };
    let mut pipe =
        match OverlappedPipeStream::new(HANDLE(pipe.into_raw_handle()), stop_event, 10_000) {
            Ok(stream) => stream,
            Err(e) => {
                eprintln!("pipe stream setup failed: {e}");
                unsafe {
                    let _ = CloseHandle(stop_event);
                }
                process::exit(1);
            }
        };

    let env = RequestEnvelope::new(req);
    if let Err(e) = write_frame(&mut pipe, &env) {
        eprintln!("IPC write failed: {e}");
        process::exit(1);
    }

    match read_frame::<_, Response>(&mut pipe) {
        Ok(resp) => {
            // BUG-044: JSON mode must also fail (exit 1) on Error
            // responses, like the text mode does.
            let is_error = matches!(resp, Response::Error { .. });
            if json_output {
                match serde_json::to_string_pretty(&resp) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("JSON encode failed: {e}");
                        unsafe {
                            let _ = CloseHandle(stop_event);
                        }
                        process::exit(1);
                    }
                }
                if is_error {
                    unsafe {
                        let _ = CloseHandle(stop_event);
                    }
                    process::exit(1);
                }
            } else if !print_response(resp) {
                unsafe {
                    let _ = CloseHandle(stop_event);
                }
                process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("IPC read failed: {e}");
            process::exit(1);
        }
    }
    drop(pipe);
    unsafe {
        let _ = CloseHandle(stop_event);
    }
}

fn print_response(resp: Response) -> bool {
    match resp {
        Response::Ack { message } => {
            println!("OK: {message}");
            true
        }
        Response::Status {
            active,
            profile,
            game_pid,
            game_exe,
            changes,
            rollback_pending,
            warnings,
            adaptive,
        } => {
            println!("active           : {active}");
            println!("rollback_pending : {rollback_pending}");
            if let Some(adaptive) = adaptive {
                if adaptive.active {
                    println!(
                        "adaptive         : {} action(s), current {:?} ms, baseline {:?} ms",
                        adaptive.actions.len(),
                        adaptive.current_ms,
                        adaptive.baseline_ms
                    );
                }
            }
            if let Some(p) = profile {
                println!("profile          : {p}");
            }
            if let (Some(pid), Some(exe)) = (game_pid, game_exe) {
                println!("game             : {exe} (pid {pid})");
            }
            println!("changes ({}):", changes.len());
            for c in changes {
                println!("  - {c}");
            }
            for warning in warnings {
                println!("warning          : {warning}");
            }
            true
        }
        Response::DryRunReport {
            would_touch,
            skipped,
            warnings,
        } => {
            println!("Would touch ({}):", would_touch.len());
            for item in would_touch {
                println!("  + {item}");
            }
            println!("Skipped ({}):", skipped.len());
            for item in skipped {
                println!("  ~ {item}");
            }
            if !warnings.is_empty() {
                println!("Warnings ({}):", warnings.len());
                for w in warnings {
                    println!("  ! {w}");
                }
            }
            true
        }
        Response::Error { code, msg } => {
            eprintln!("ERROR [{code}]: {msg}");
            false
        }
        Response::Metrics {
            per_process_bps,
            ping_ms,
            diagnosis,
            suggestion,
        } => {
            println!(
                "ping_ms   : {}",
                ping_ms.map_or_else(|| String::from("n/a"), |p| format!("{p:.1} ms"))
            );
            if let Some(d) = diagnosis {
                println!("diagnosis : {d}");
            }
            if let Some(s) = suggestion {
                println!("suggestion: {s}");
            }
            println!("top processes ({}):", per_process_bps.len());
            for p in per_process_bps {
                println!(
                    "  - {:<24} (pid {:>5})  rx={:>7.1} kbps  tx={:>7.1} kbps",
                    p.exe,
                    p.pid,
                    p.rx_bps as f64 / 1000.0,
                    p.tx_bps as f64 / 1000.0
                );
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_args;
    use radial_ipc::Request;

    #[test]
    fn recover_force_clear_requires_the_explicit_flag() {
        assert_eq!(parse_args(&["recover".into()]).unwrap(), Request::Recover);
        assert_eq!(
            parse_args(&["recover".into(), "--force-clear".into()]).unwrap(),
            Request::RecoverForceClear
        );
        assert!(parse_args(&["recover".into(), "--force-clear".into(), "extra".into()]).is_err());
        assert!(parse_args(&["recover".into(), "--force".into()]).is_err());
    }

    #[test]
    fn trailing_arguments_are_rejected() {
        // BUG-044: extra args must not be silently ignored.
        assert!(parse_args(&["off".into(), "extra".into()]).is_err());
        assert!(parse_args(&["status".into(), "--verbose".into()]).is_err());
        assert!(parse_args(&["status-json".into(), "x".into()]).is_err());
        assert!(parse_args(&["metrics".into(), "x".into()]).is_err());
        assert!(parse_args(&["add-protected".into(), "a.exe".into(), "b.exe".into()]).is_err());
        assert!(parse_args(&[
            "add-throttle".into(),
            "a.exe".into(),
            "64".into(),
            "x".into()
        ])
        .is_err());
        assert!(parse_args(&["dry-run".into(), "balanced".into(), "extra".into()]).is_err());
        assert!(parse_args(&["off".into()]).is_ok());
        assert!(parse_args(&["add-throttle".into(), "a.exe".into(), "64".into()]).is_ok());
    }
}
