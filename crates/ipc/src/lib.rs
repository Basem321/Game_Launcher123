//! Shared IPC wire protocol and 4-byte length-prefixed JSON framing
//! for communication with the `RadialGuard` Named Pipe server.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

mod events;
pub use events::{GuardEvent, GuardEventEnvelope};

pub const PIPE_NAME: &str = r"\\.\pipe\RadialGuard";
pub const AGENT_PIPE_NAME: &str = r"\\.\pipe\RadialGuardAgent";
pub const EVENTS_PIPE_NAME: &str = r"\\.\pipe\RadialGuardEvents";
pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_FRAME_BYTES: usize = 64 * 1024;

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
#[serde(tag = "type")]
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
    Recover,
    RecoverForceClear,
    GetMetrics,
    AgentHeartbeat,
}

impl Request {
    /// Rejects executable paths at the wire boundary; actuator targets are executable names only.
    pub fn validate(&self) -> Result<(), &'static str> {
        let exe = match self {
            Self::GameStarted { exe_hint: exe, .. }
            | Self::AddUserProtected { exe }
            | Self::AddUserThrottle { exe, .. } => Some(exe),
            _ => None,
        };
        if exe.is_some_and(|name| {
            name.trim().is_empty() || name.contains(['\\', '/', ':']) || name != name.trim()
        }) {
            return Err("exe must be a file name without a path");
        }
        let profile = match self {
            Self::GameStarted { profile, .. } | Self::DryRun { profile } => Some(profile),
            _ => None,
        };
        if profile.is_some_and(|name| {
            name.trim().is_empty() || name.contains(['\\', '/', ':']) || name != name.trim()
        }) {
            return Err("profile must be a name, not a path");
        }
        Ok(())
    }
}

/// Reads a client request while rejecting any client-supplied process ID field.
pub fn read_request_frame<R: Read>(reader: &mut R) -> io::Result<RequestEnvelope> {
    let value: serde_json::Value = read_frame(reader)?;
    if value
        .as_object()
        .is_some_and(|object| object.contains_key("pid"))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "client-supplied pid is forbidden",
        ));
    }
    serde_json::from_value(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Per-process network rate snapshot carried inside `Response::Metrics`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessBps {
    pub pid: u32,
    pub exe: String,
    pub rx_bps: u64,
    pub tx_bps: u64,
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
    let json = serde_json::to_vec(msg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if json.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("frame size {} exceeds {} bytes", json.len(), MAX_FRAME_BYTES),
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
    serde_json::from_slice(&payload)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn wire_json_matches_master_plan_example() {
        let raw = r#"{"v":1,"type":"GameStarted","exe_hint":"game.exe","profile":"balanced"}"#;
        let parsed: RequestEnvelope = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.v, 1);
        assert_eq!(
            parsed.kind,
            Request::GameStarted {
                exe_hint: "game.exe".into(),
                profile: "balanced".into()
            }
        );
    }

    #[test]
    fn request_frame_rejects_client_supplied_pid() {
        let value = serde_json::json!({
            "v": 1,
            "type": "GameStarted",
            "pid": 4120,
            "exe_hint": "game.exe",
            "profile": "balanced"
        });
        let mut cursor = Cursor::new(encode_frame(&value).unwrap());
        let error = read_request_frame(&mut cursor).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("client-supplied pid"));
    }

    #[test]
    fn frame_round_trip_and_limit_enforcement() {
        let req = RequestEnvelope::new(Request::DryRun {
            profile: "balanced".into(),
        });
        let frame = encode_frame(&req).unwrap();
        let mut cursor = Cursor::new(frame);
        let decoded: RequestEnvelope = read_frame(&mut cursor).unwrap();
        assert_eq!(decoded, req);

        // Reject oversized frame length header
        let mut bad = Vec::new();
        bad.extend_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
        let mut bad_cur = Cursor::new(bad);
        let err = read_frame::<_, RequestEnvelope>(&mut bad_cur).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn response_variants_round_trip() {
        let resp = Response::DryRunReport {
            would_touch: vec!["service:BITS".into()],
            skipped: vec!["service:vgc".into()],
            warnings: vec![],
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &resp).unwrap();
        let mut cur = Cursor::new(buf);
        let decoded: Response = read_frame(&mut cur).unwrap();
        assert_eq!(decoded, resp);
    }

    #[test]
    fn older_status_payloads_default_to_no_warnings() {
        let old = r#"{"type":"Status","active":false,"profile":null,"game_pid":null,"game_exe":null,"changes":[],"rollback_pending":false}"#;
        let response: Response = serde_json::from_str(old).unwrap();
        assert!(matches!(response, Response::Status { warnings, .. } if warnings.is_empty()));
    }

    #[test]
    fn request_validation_rejects_paths_but_accepts_executable_names() {
        assert!(Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "balanced".into(),
        }
        .validate()
        .is_ok());
        for exe in [r"C:\Games\game.exe", r"..\game.exe", "/tmp/game.exe"] {
            assert!(Request::AddUserThrottle {
                exe: exe.into(),
                kbps: 256,
            }
            .validate()
            .is_err());
        }
        assert!(Request::DryRun {
            profile: r"C:\profile.json".into(),
        }
        .validate()
        .is_err());
    }

}
