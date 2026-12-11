use radial_ipc::Request;

pub(super) fn parse_args(args: &[String]) -> Result<Request, String> {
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
        // BUG-044: trailing arguments are errors, not silently ignored.
        "off" if rest.is_empty() => Ok(Request::Off),
        "status" | "status-json" if rest.is_empty() => Ok(Request::Status),
        "metrics" if rest.is_empty() => Ok(Request::GetMetrics),
        "recover" => match rest {
            [] => Ok(Request::Recover),
            [flag] if flag == "--force-clear" => Ok(Request::RecoverForceClear),
            _ => Err("usage: guard-cli recover [--force-clear]".into()),
        },
        "dry-run" => {
            let profile = if rest.is_empty() {
                String::from("balanced")
            } else if rest[0] == "--profile" {
                if rest.len() != 2 {
                    return Err("--profile requires a value".into());
                }
                rest[1].clone()
            } else if rest.len() == 1 {
                rest[0].clone()
            } else {
                return Err("usage: guard-cli dry-run [profile|--profile <profile>]".into());
            };
            Ok(Request::DryRun { profile })
        }
        "add-protected" => {
            let [exe] = rest else {
                return Err("usage: guard-cli add-protected <exe>".into());
            };
            Ok(Request::AddUserProtected { exe: exe.clone() })
        }
        "add-throttle" => {
            let [exe, kbps_raw] = rest else {
                return Err("usage: guard-cli add-throttle <exe> <kbps>".into());
            };
            let kbps = kbps_raw
                .parse::<u32>()
                .map_err(|_| "invalid kbps integer")?;
            Ok(Request::AddUserThrottle {
                exe: exe.clone(),
                kbps,
            })
        }
        "off" | "status" | "status-json" | "metrics" => Err(format!("'{cmd}' takes no arguments")),
        other => Err(format!("unknown command '{other}'")),
    }
}

pub(super) fn print_usage() {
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
