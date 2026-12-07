//! Small CLI client (`on`, `off`, `status`, `dry-run`) talking to `RadialGuard` over Named Pipe.

use radial_ipc::pipe_server::open_pipe_client;
use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, PIPE_NAME};
use std::process;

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

    let mut pipe = match open_pipe_client(PIPE_NAME) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Failed to connect to {PIPE_NAME}: {e}");
            eprintln!("Ensure the RadialGuard service is installed and running.");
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
            if json_output {
                match serde_json::to_string_pretty(&resp) {
                    Ok(text) => println!("{text}"),
                    Err(e) => {
                        eprintln!("JSON encode failed: {e}");
                        process::exit(1);
                    }
                }
            } else if !print_response(resp) {
                process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("IPC read failed: {e}");
            process::exit(1);
        }
    }
}

fn parse_args(args: &[String]) -> Result<Request, String> {
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        return Err("missing command".into());
    };
    let rest = &args[1..];
    match cmd {
        "on" => {
            let mut profile = String::from("balanced");
            let mut exe = String::from("manual-cli.exe");
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--profile" => {
                        i += 1;
                        profile = rest.get(i).ok_or("--profile requires a value")?.clone();
                    }
                    "--exe" | "--exe-hint" => {
                        i += 1;
                        exe = rest.get(i).ok_or("--exe requires a value")?.clone();
                    }
                    other => return Err(format!("unknown option '{other}'")),
                }
                i += 1;
            }
            Ok(Request::GameStarted {
                exe_hint: exe,
                profile,
            })
        }
        "off" => Ok(Request::Off),
        "status" | "status-json" => Ok(Request::Status),
        "metrics" => Ok(Request::GetMetrics),
        "recover" => match rest {
            [] => Ok(Request::Recover),
            [flag] if flag == "--force-clear" => Ok(Request::RecoverForceClear),
            _ => Err("usage: guard-cli recover [--force-clear]".into()),
        },
        "dry-run" => {
            let mut profile = String::from("balanced");
            if let Some(first) = rest.first() {
                if first == "--profile" {
                    profile = rest.get(1).ok_or("--profile requires a value")?.clone();
                } else {
                    profile = first.clone();
                }
            }
            Ok(Request::DryRun { profile })
        }
        "add-protected" => {
            let exe = rest
                .first()
                .ok_or("usage: guard-cli add-protected <exe>")?
                .clone();
            Ok(Request::AddUserProtected { exe })
        }
        "add-throttle" => {
            let exe = rest
                .first()
                .ok_or("usage: guard-cli add-throttle <exe> <kbps>")?
                .clone();
            let kbps = rest
                .get(1)
                .ok_or("usage: guard-cli add-throttle <exe> <kbps>")?
                .parse::<u32>()
                .map_err(|_| "invalid kbps integer")?;
            Ok(Request::AddUserThrottle { exe, kbps })
        }
        other => Err(format!("unknown command '{other}'")),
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

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  guard-cli on [--profile balanced|aggressive] [--exe-hint <name.exe>]");
    eprintln!("  guard-cli off");
    eprintln!("  guard-cli status");
    eprintln!("  guard-cli status-json");
    eprintln!("  guard-cli metrics");
    eprintln!("  guard-cli recover [--force-clear]");
    eprintln!("  guard-cli dry-run [--profile balanced|aggressive]");
    eprintln!("  guard-cli add-protected <exe>");
    eprintln!("  guard-cli add-throttle <exe> <kbps>");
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
}
