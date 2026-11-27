//! Minimal Named Pipe IPC client for `guard-agent`.

use radial_ipc::{read_frame, write_frame, PIPE_NAME, Request, RequestEnvelope, Response};
use std::fs::OpenOptions;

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
