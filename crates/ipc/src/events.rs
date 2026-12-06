use crate::PROTOCOL_VERSION;
use serde::{Deserialize, Serialize};

/// Agent subscription handshake and service-to-agent process lifecycle events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum GuardEvent {
    Subscribe,
    SetGuardEnabled {
        enabled: bool,
    },
    ProcessStarted {
        pid: u32,
        /// Parent PID from the kernel process event; 0 when unavailable.
        #[serde(default)]
        parent_pid: u32,
        image_path: String,
        exe_name: String,
        start_time: u64,
    },
    ProcessStopped {
        pid: u32,
        start_time: u64,
    },
}

/// Versioned envelope for the persistent `RadialGuardEvents` subscription pipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardEventEnvelope {
    pub v: u8,
    #[serde(flatten)]
    pub event: GuardEvent,
}

impl GuardEventEnvelope {
    pub fn new(event: GuardEvent) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            event,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{encode_frame, read_frame};
    use std::io::Cursor;

    #[test]
    fn event_subscription_and_process_events_round_trip_with_framing() {
        let events = [
            GuardEventEnvelope::new(GuardEvent::Subscribe),
            GuardEventEnvelope::new(GuardEvent::ProcessStarted {
                pid: 4120,
                parent_pid: 1234,
                image_path: r"C:\Games\Example\game.exe".into(),
                exe_name: "game.exe".into(),
                start_time: 987654,
            }),
            GuardEventEnvelope::new(GuardEvent::ProcessStopped {
                pid: 4120,
                start_time: 987654,
            }),
        ];
        for expected in events {
            let frame = encode_frame(&expected).unwrap();
            let mut cursor = Cursor::new(frame);
            let decoded: GuardEventEnvelope = read_frame(&mut cursor).unwrap();
            assert_eq!(decoded, expected);
        }
    }
}
