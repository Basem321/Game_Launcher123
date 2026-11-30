//! Minimal Named Pipe IPC client for `guard-agent`.

use radial_ipc::{read_frame, write_frame, PIPE_NAME, Request, RequestEnvelope, Response};
use std::fs::OpenOptions;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub fn send_request(req: Request) -> Result<Response, String> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(PIPE_NAME)
        .map_err(|e| format!("Failed to open {PIPE_NAME}: {e}"))?;
    let env = RequestEnvelope::new(req);
    write_frame(&mut pipe, &env).map_err(|e| format!("IPC write failed: {e}"))?;
    read_frame::<_, Response>(&mut pipe).map_err(|e| format!("IPC read failed: {e}"))
}

/// Keeps the service informed that the user-session agent is connected.
pub fn spawn_heartbeat(stop: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let _ = send_request(Request::AgentHeartbeat);
            for _ in 0..10 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(Duration::from_secs(1));
            }
        }
    })
}
