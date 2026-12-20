//! Elevated on-demand helper: owns the Wintun adapter, owned /32 host
//! routes, and the authenticated relay transport for Lower the Ping!.
//! Exits when the launcher asks it to stop, when the launcher process it
//! was started for exits, or when a relay failure triggers fail-open route
//! restoration.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod helper {
    use radial_network_path::remote::{decode_key, ClientIdentity};
    use radial_network_path::routes::RouteSpec;
    use radial_steering::engine::{PumpReport, SteeringConfig, SteeringEngine};
    use radial_steering::helper_support::{
        process_alive, request, route_service, serve_pipe, should_stop_on_launcher_exit,
    };
    use radial_steering::transport::ClientTransport;
    use radial_steering::wintun::WintunDevice;
    use radial_steering::TunDevice;
    use serde::Deserialize;
    use serde_json::{json, Value};
    use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    struct Session {
        engine: SteeringEngine<WintunDevice, ClientTransport>,
        routes: Vec<RouteSpec>,
    }

    #[derive(Deserialize)]
    struct Target {
        ip: String,
        port: u16,
    }

    #[derive(Deserialize)]
    struct StartRequest {
        #[serde(rename = "relayHost")]
        relay_host: String,
        #[serde(rename = "relayPort")]
        relay_port: u16,
        #[serde(rename = "serverKey")]
        server_key: String,
        #[serde(rename = "clientSecret")]
        client_secret: String,
        #[serde(default)]
        targets: Vec<Target>,
    }

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1)
    }

    fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
        (host, port)
            .to_socket_addrs()
            .map_err(|_| "host could not be resolved".to_owned())?
            .next()
            .ok_or_else(|| "host resolved to no address".to_owned())
    }

    fn restore_routes(journal: &Path) -> Value {
        let mut service = route_service(journal);
        match service.restore(now_ms()) {
            Ok(report) => json!({
                "restored": report.restored.len(),
                "clearedAbsent": report.cleared_absent.len(),
                "failed": report.failed.len(),
                "remainingOwned": report.remaining_owned,
            }),
            Err(error) => json!({"error": error.to_string()}),
        }
    }

    fn stop_session(slot: &mut Option<Session>, journal: &Path) -> Value {
        if let Some(session) = slot.take() {
            let mut service = route_service(journal);
            let restored = service
                .restore(now_ms())
                .map(|r| r.restored.len())
                .unwrap_or(0);
            let _ = session.engine.tun().name();
            let name = session.engine.tun().name().to_owned();
            drop(session);
            return json!({"stopped": true, "adapter": name, "routesRestored": restored});
        }
        json!({"stopped": true, "wasActive": false})
    }

    fn start_session(
        request: &StartRequest,
        wintun_dll: &Path,
        journal: &Path,
        slot: &mut Option<Session>,
    ) -> Result<Value, String> {
        let _ = stop_session(slot, journal);
        let identity = ClientIdentity::from_encoded(&request.client_secret)
            .map_err(|_| "client secret is invalid".to_owned())?;
        let server_public = decode_key(&request.server_key)
            .map_err(|_| "relay public key is invalid".to_owned())?;
        let relay_addr = resolve(&request.relay_host, request.relay_port)?;
        let device = WintunDevice::open(wintun_dll, "10.66.0.2".parse().unwrap(), 24)?;
        let interface_index = device.interface_index();
        let mut service = route_service(journal);
        let mut applied = Vec::new();
        for target in &request.targets {
            let ip: IpAddr = target
                .ip
                .parse()
                .map_err(|_| "target must be an IPv4 address".to_owned())?;
            if !ip.is_ipv4() || target.port == 0 {
                continue;
            }
            let spec = RouteSpec {
                destination: ip,
                prefix_len: 32,
                interface_index,
                next_hop: None,
                metric: 5,
            };
            let preview = service
                .preview(spec.clone(), now_ms())
                .map_err(|error| error.to_string())?;
            if !preview.can_apply {
                continue;
            }
            if service.apply(&preview.confirmation_token, now_ms()).is_ok() {
                applied.push(spec);
            }
        }
        let transport =
            ClientTransport::new(identity, server_public, relay_addr, Duration::from_secs(2));
        let mut engine = SteeringEngine::new(device, transport, SteeringConfig::default());
        engine.start();
        let name = engine.tun().name().to_owned();
        *slot = Some(Session {
            engine,
            routes: applied.clone(),
        });
        Ok(json!({
            "started": true,
            "adapter": name,
            "interfaceIndex": interface_index,
            "routes": applied.len(),
        }))
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut wintun_dll = None;
        let mut pipe_name = None;
        let mut data_dir = None;
        let mut sid = None;
        let mut launcher_pid = None;
        let mut index = 0;
        while index < args.len() {
            let value = args.get(index + 1).cloned().unwrap_or_default();
            match args[index].as_str() {
                "--wintun" => wintun_dll = Some(PathBuf::from(value)),
                "--pipe" => pipe_name = Some(value),
                "--data-dir" => data_dir = Some(PathBuf::from(value)),
                "--user-sid" => sid = Some(value),
                "--launcher-pid" => launcher_pid = value.parse::<u32>().ok(),
                _ => return Err("unknown helper argument".into()),
            }
            index += 2;
        }
        let wintun_dll = wintun_dll.ok_or("--wintun is required")?;
        let pipe_name = pipe_name.ok_or("--pipe is required")?;
        let data_dir = data_dir.ok_or("--data-dir is required")?;
        let journal = data_dir.join("network_path_routes.json");
        let sddl = radial_ipc::pipe_server::build_user_pipe_sddl(sid.as_deref());
        // Crash recovery: restore any journaled owned routes before serving.
        let startup_restore = restore_routes(&journal);
        let slot: Arc<Mutex<Option<Session>>> = Arc::new(Mutex::new(None));
        if let Some(pid) = launcher_pid {
            // Launcher exit: when the launcher process disappears, restore
            // journaled routes and exit. Uses a Toolhelp snapshot (no handle
            // to the launcher is kept open).
            let watch_slot = Arc::clone(&slot);
            let watch_journal = journal.clone();
            thread::spawn(move || loop {
                thread::sleep(Duration::from_secs(2));
                if should_stop_on_launcher_exit(Some(pid), process_alive(pid)) {
                    let mut guard = match watch_slot.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    let _ = stop_session(&mut guard, &watch_journal);
                    std::process::exit(0);
                }
            });
        }
        let pump_slot = Arc::clone(&slot);
        let pump_journal = journal.clone();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(5));
            let mut guard = match pump_slot.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let fail_open = match guard.as_mut() {
                Some(session) => {
                    let report: PumpReport = session.engine.pump(now_ms());
                    report.fail_open
                }
                None => None,
            };
            if fail_open.is_some() {
                let _ = stop_session(&mut guard, &pump_journal);
            }
        });
        let handler_slot = Arc::clone(&slot);
        let handler_journal = journal.clone();
        let handler_dll = wintun_dll.clone();
        serve_pipe(&pipe_name, &sddl, move |line| {
            let value: Value = match serde_json::from_str(line) {
                Ok(value) => value,
                Err(_) => return json!({"ok": false, "error": "invalid JSON"}).to_string(),
            };
            let cmd = value.get("cmd").and_then(Value::as_str).unwrap_or("");
            let mut guard = match handler_slot.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match cmd {
                "status" => {
                    let active = guard.is_some();
                    let routes = guard.as_ref().map(|s| s.routes.len()).unwrap_or(0);
                    json!({
                        "ok": true,
                        "active": active,
                        "routes": routes,
                        "startupRestore": startup_restore,
                        "steering": "ipv4-udp-only",
                    })
                    .to_string()
                }
                "start" => match serde_json::from_value::<StartRequest>(value) {
                    Ok(req) => {
                        match start_session(&req, &handler_dll, &handler_journal, &mut guard) {
                            Ok(mut response) => {
                                response["ok"] = json!(true);
                                response.to_string()
                            }
                            Err(error) => json!({"ok": false, "error": error}).to_string(),
                        }
                    }
                    Err(_) => json!({"ok": false, "error": "invalid start request"}).to_string(),
                },
                "stop" => {
                    let mut response = stop_session(&mut guard, &handler_journal);
                    response["ok"] = json!(true);
                    // `stopping` makes serve_pipe return so the helper exits
                    // after restoring routes; the next start elevates again.
                    response["stopping"] = json!(true);
                    response.to_string()
                }
                "shutdown" => {
                    let _ = stop_session(&mut guard, &handler_journal);
                    json!({"ok": true, "stopping": true}).to_string()
                }
                _ => json!({"ok": false, "error": "unknown command"}).to_string(),
            }
        })
    }

    #[allow(dead_code)]
    fn _request_kept(pipe: &str) -> Result<String, String> {
        request(pipe, "{\"cmd\":\"status\"}", 500)
    }
}

fn main() {
    #[cfg(windows)]
    {
        if let Err(error) = helper::run() {
            eprintln!("lower-ping-helper: {error}");
            std::process::exit(2);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("lower-ping-helper: Windows-only helper");
        std::process::exit(2);
    }
}
