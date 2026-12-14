//! Shared IPC wire protocol and 4-byte length-prefixed JSON framing
//! for communication with the `RadialGuard` Named Pipe server.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

mod events;
pub use events::{GuardEvent, GuardEventEnvelope};
#[cfg(windows)]
pub mod session_context;
mod wire;
pub use wire::{AdaptiveActionReport, AdaptiveDecision, AdaptiveReport, ProcessBps};
#[cfg(windows)]
pub mod pipe_server;
#[cfg(windows)]
mod pipe_sid;
#[cfg(windows)]
mod pipe_stream;

pub const PIPE_NAME: &str = r"\\.\pipe\RadialGuard";
pub const AGENT_PIPE_NAME: &str = r"\\.\pipe\RadialGuardAgent";
pub const EVENTS_PIPE_NAME: &str = r"\\.\pipe\RadialGuardEvents";
pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_FRAME_BYTES: usize = 64 * 1024;
/// Hard cap on the PIDs one `SessionContext` report may carry.
pub const MAX_SESSION_PIDS: usize = 64;
const MAX_EXE_NAME_BYTES: usize = 260;
const MAX_PROFILE_NAME_BYTES: usize = 64;
const MAX_THROTTLE_KBPS: u32 = 1_000_000;
const MAX_OFFENDER_ID_BYTES: usize = 64;

/// Versioned request envelope matching Master Plan Section 6.5.
/// Clients may only pass an executable hint, profile, executable name, and throttle rate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestEnvelope {
    pub v: u8,
    #[serde(flatten)]
    pub kind: Request,
}

impl RequestEnvelope {
    /// Wraps a `Request` with the current protocol version (`v = 1`).
    pub fn new(kind: Request) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            kind,
        }
    }
}

/// Client-to-service command variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum Request {
    GameStarted {
        exe_hint: String,
        profile: String,
    },
    Off,
    Status,
    DryRun {
        profile: String,
    },
    AddUserProtected {
        exe: String,
    },
    AddUserThrottle {
        exe: String,
        kbps: u32,
    },
    /// Permanently exempts one executable from adaptive actions for this user.
    ProtectApp {
        exe: String,
    },
    /// Restores one adaptive action immediately (never accepts a PID or path).
    RestoreOffender {
        id: String,
    },
    Recover,
    RecoverForceClear,
    GetMetrics,
    AgentHeartbeat,
    /// User-session signals the service cannot read from session 0.
    ///
    /// Sent by `guard-agent` only while a session is active. The service accepts
    /// these PIDs as *exclusions only*: they can protect a process from adaptive
    /// actions and are never used to target one, and the client's session is
    /// verified from the pipe, not from the payload.
    SessionContext {
        #[serde(default)]
        active_audio_pids: Vec<u32>,
        #[serde(default)]
        foreground_pid: Option<u32>,
    },
}

impl Request {
    /// Rejects executable paths at the wire boundary; actuator targets are executable names only.
    pub fn validate(&self) -> Result<(), &'static str> {
        let exe = match self {
            Self::GameStarted { exe_hint, .. } => Some(exe_hint),
            Self::AddUserProtected { exe }
            | Self::AddUserThrottle { exe, .. }
            | Self::ProtectApp { exe } => Some(exe),
            _ => None,
        };
        if exe.is_some_and(|name| !valid_wire_name(name, MAX_EXE_NAME_BYTES)) {
            return Err("exe must be a file name without a path");
        }
        if let Self::RestoreOffender { id } = self {
            if id.is_empty()
                || id.len() > MAX_OFFENDER_ID_BYTES
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err("id must be an adaptive action id");
            }
        }
        let profile = match self {
            Self::GameStarted { profile, .. } | Self::DryRun { profile } => Some(profile),
            _ => None,
        };
        if profile.is_some_and(|name| !valid_wire_name(name, MAX_PROFILE_NAME_BYTES)) {
            return Err("profile must be a name, not a path");
        }
        if let Self::AddUserThrottle { kbps, .. } = self {
            if !(1..=MAX_THROTTLE_KBPS).contains(kbps) {
                return Err("kbps must be between 1 and 1000000");
            }
        }
        if let Self::SessionContext {
            active_audio_pids,
            foreground_pid,
        } = self
        {
            if active_audio_pids.len() > MAX_SESSION_PIDS {
                return Err("active_audio_pids exceeds the 64 PID cap");
            }
            // BUG-037: the wire boundary sanitizes too — never trust the
            // sender to drop system/duplicate PIDs. PID 0/1..=4 are the
            // idle/system processes; duplicates are protocol noise.
            let mut seen: Vec<u32> = Vec::with_capacity(active_audio_pids.len());
            for pid in active_audio_pids {
                if *pid <= 4 || seen.contains(pid) {
                    return Err("active_audio_pids contains a system or duplicate PID");
                }
                seen.push(*pid);
            }
            if foreground_pid.is_some_and(|pid| pid <= 4) {
                return Err("foreground_pid is a system PID");
            }
        }
        Ok(())
    }
}

fn valid_wire_name(value: &str, max_bytes: usize) -> bool {
    // BUG-037: also reject traversal tokens and pattern wildcards —
    // downstream code must never receive "..", ".", or "*…*" as a name.
    !value.trim().is_empty()
        && value != "."
        && value != ".."
        && value.len() <= max_bytes
        && value == value.trim()
        && !value.contains(['\\', '/', ':', '*', '?'])
        && !value.chars().any(char::is_control)
}

/// Reads a client request while rejecting any client-supplied process ID field.
pub fn read_request_frame<R: Read>(reader: &mut R) -> io::Result<RequestEnvelope> {
    let value: serde_json::Value = read_frame(reader)?;
    let Some(object) = value.as_object() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "request envelope must be a JSON object",
        ));
    };
    if object.contains_key("pid") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "client-supplied pid is forbidden",
        ));
    }
    let request_type = object.get("type").and_then(serde_json::Value::as_str);
    let fields: &[&str] = match request_type {
        Some("GameStarted") => &["v", "type", "exe_hint", "profile"],
        Some(
            "Off" | "Status" | "Recover" | "RecoverForceClear" | "GetMetrics" | "AgentHeartbeat",
        ) => &["v", "type"],
        Some("DryRun") => &["v", "type", "profile"],
        Some("AddUserProtected") => &["v", "type", "exe"],
        Some("AddUserThrottle") => &["v", "type", "exe", "kbps"],
        Some("ProtectApp") => &["v", "type", "exe"],
        Some("RestoreOffender") => &["v", "type", "id"],
        Some("SessionContext") => &["v", "type", "active_audio_pids", "foreground_pid"],
        _ => &["v", "type"],
    };
    if let Some(field) = object
        .keys()
        .find(|field| !fields.contains(&field.as_str()))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unknown request field '{field}'"),
        ));
    }
    serde_json::from_value(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Service-to-client response variants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Response {
    Ack {
        message: String,
    },
    Status {
        active: bool,
        profile: Option<String>,
        game_pid: Option<u32>,
        game_exe: Option<String>,
        changes: Vec<String>,
        rollback_pending: bool,
        #[serde(default)]
        warnings: Vec<String>,
        #[serde(default)]
        adaptive: Option<Box<AdaptiveReport>>,
    },
    DryRunReport {
        would_touch: Vec<String>,
        skipped: Vec<String>,
        warnings: Vec<String>,
    },
    Error {
        code: String,
        msg: String,
    },
    Metrics {
        per_process_bps: Vec<ProcessBps>,
        ping_ms: Option<f64>,
        #[serde(default)]
        diagnosis: Option<String>,
        #[serde(default)]
        suggestion: Option<String>,
    },
}

/// Encodes any serializable message into a 4-byte LE length-prefixed frame.
pub fn encode_frame<T: Serialize>(msg: &T) -> io::Result<Vec<u8>> {
    let json =
        serde_json::to_vec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if json.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "frame size {} exceeds {} bytes",
                json.len(),
                MAX_FRAME_BYTES
            ),
        ));
    }
    let len = json.len() as u32;
    let mut buf = Vec::with_capacity(4 + json.len());
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(&json);
    Ok(buf)
}

/// Writes a framed JSON message to a stream and flushes it.
pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, msg: &T) -> io::Result<()> {
    let frame = encode_frame(msg)?;
    writer.write_all(&frame)?;
    writer.flush()
}

/// Reads and deserializes a 4-byte LE length-prefixed JSON message.
pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(reader: &mut R) -> io::Result<T> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid frame length: {len}"),
        ));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    serde_json::from_slice(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
