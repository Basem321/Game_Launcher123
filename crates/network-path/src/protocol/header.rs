//! Fixed 40-byte big-endian header; ciphertext length includes the AEAD tag.

use crate::config::MAX_DATAGRAM;
use crate::error::{EngineError, Result};

pub const HEADER_LEN: usize = 40;
pub const TAG_LEN: usize = 16;
pub const MAX_WIRE_LEN: usize = HEADER_LEN + MAX_DATAGRAM + TAG_LEN;
const MAGIC: &[u8; 4] = b"RNP1";
const VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum MessageType {
    Data = 1,
    Probe = 2,
    ProbeResponse = 3,
    Heartbeat = 4,
    SessionSetup = 5,
    SessionTeardown = 6,
    PathHealth = 7,
}

impl MessageType {
    fn from_wire(value: u8) -> Result<Self> {
        match value {
            1 => Ok(Self::Data),
            2 => Ok(Self::Probe),
            3 => Ok(Self::ProbeResponse),
            4 => Ok(Self::Heartbeat),
            5 => Ok(Self::SessionSetup),
            6 => Ok(Self::SessionTeardown),
            7 => Ok(Self::PathHealth),
            _ => Err(EngineError::new(
                "InvalidMessage",
                "unknown or reserved message type",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub message_type: MessageType,
    pub session_id: u64,
    pub sequence: u64,
    pub path_id: u16,
    pub key_id: u16,
    pub timestamp_ms: u64,
    pub payload_len: u32,
}

impl Header {
    pub fn new(
        message_type: MessageType,
        session_id: u64,
        sequence: u64,
        path_id: u16,
        timestamp_ms: u64,
    ) -> Self {
        Self {
            message_type,
            session_id,
            sequence,
            path_id,
            key_id: 0,
            timestamp_ms,
            payload_len: TAG_LEN as u32,
        }
    }

    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        out[0..4].copy_from_slice(MAGIC);
        out[4] = VERSION;
        out[5] = self.message_type as u8;
        out[6..8].copy_from_slice(&0u16.to_be_bytes());
        out[8..16].copy_from_slice(&self.session_id.to_be_bytes());
        out[16..24].copy_from_slice(&self.sequence.to_be_bytes());
        out[24..26].copy_from_slice(&self.path_id.to_be_bytes());
        out[26..28].copy_from_slice(&self.key_id.to_be_bytes());
        out[28..36].copy_from_slice(&self.timestamp_ms.to_be_bytes());
        out[36..40].copy_from_slice(&self.payload_len.to_be_bytes());
        out
    }

    pub fn decode(input: &[u8], max_payload: usize) -> Result<Self> {
        if input.len() < HEADER_LEN || input.len() > HEADER_LEN + max_payload + TAG_LEN {
            return Err(EngineError::new(
                "InvalidLength",
                "packet is outside the configured size bounds",
            ));
        }
        if &input[0..4] != MAGIC || input[4] != VERSION {
            return Err(EngineError::new(
                "InvalidVersion",
                "protocol magic or version mismatch",
            ));
        }
        let flags = u16::from_be_bytes(input[6..8].try_into().unwrap());
        let header = Self {
            message_type: MessageType::from_wire(input[5])?,
            session_id: u64::from_be_bytes(input[8..16].try_into().unwrap()),
            sequence: u64::from_be_bytes(input[16..24].try_into().unwrap()),
            path_id: u16::from_be_bytes(input[24..26].try_into().unwrap()),
            key_id: u16::from_be_bytes(input[26..28].try_into().unwrap()),
            timestamp_ms: u64::from_be_bytes(input[28..36].try_into().unwrap()),
            payload_len: u32::from_be_bytes(input[36..40].try_into().unwrap()),
        };
        let payload_len = header.payload_len as usize;
        if flags != 0
            || header.session_id == 0
            || header.path_id == 0
            || header.timestamp_ms == 0
            || !(TAG_LEN..=max_payload + TAG_LEN).contains(&payload_len)
            || input.len() != HEADER_LEN + payload_len
        {
            return Err(EngineError::new(
                "InvalidHeader",
                "header fields or payload length are invalid",
            ));
        }
        Ok(header)
    }
}
