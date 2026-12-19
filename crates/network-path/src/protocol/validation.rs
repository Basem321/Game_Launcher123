//! Post-authentication message invariants and timestamp bounds.

use super::header::{Header, MessageType};
use crate::error::{EngineError, Result};

pub const MAX_FUTURE_SKEW_MS: u64 = 30_000;
pub const MAX_PACKET_AGE_MS: u64 = 120_000;

pub fn validate_plaintext(
    header: &Header,
    payload: &[u8],
    now_ms: u64,
    max_payload: usize,
) -> Result<()> {
    if payload.len() > max_payload
        || now_ms.saturating_sub(header.timestamp_ms) > MAX_PACKET_AGE_MS
        || header.timestamp_ms.saturating_sub(now_ms) > MAX_FUTURE_SKEW_MS
    {
        return Err(EngineError::new(
            "InvalidTimestamp",
            "packet timestamp or payload size is outside accepted bounds",
        ));
    }
    let valid = match header.message_type {
        MessageType::Data | MessageType::SessionSetup => header.sequence > 0,
        MessageType::Probe | MessageType::ProbeResponse => {
            header.sequence > 0 && payload.len() <= 64
        }
        MessageType::Heartbeat | MessageType::PathHealth => payload.len() <= 128,
        MessageType::SessionTeardown => payload.is_empty(),
    };
    valid.then_some(()).ok_or_else(|| {
        EngineError::new("InvalidMessage", "message fields are invalid for its type")
    })
}
