//! Authenticated packet encode/decode; validation precedes session mutation.

use super::crypto::{Direction, Keyring};
use super::header::{Header, MessageType, HEADER_LEN};
use super::validation::validate_plaintext;
use crate::error::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub header: Header,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(
        message_type: MessageType,
        session_id: u64,
        sequence: u64,
        path_id: u16,
        timestamp_ms: u64,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            header: Header::new(message_type, session_id, sequence, path_id, timestamp_ms),
            payload,
        }
    }

    pub fn seal(
        &self,
        keys: &Keyring,
        direction: Direction,
        max_payload: usize,
    ) -> Result<Vec<u8>> {
        validate_plaintext(
            &self.header,
            &self.payload,
            self.header.timestamp_ms,
            max_payload,
        )?;
        let mut header = self.header;
        header.payload_len = (self.payload.len() + super::header::TAG_LEN) as u32;
        keys.seal(&mut header, self.payload.clone(), direction)
    }

    pub fn open(
        input: &[u8],
        keys: &Keyring,
        direction: Direction,
        now_ms: u64,
        max_payload: usize,
    ) -> Result<Self> {
        let header = Header::decode(input, max_payload)?;
        let payload = keys.open(&header, &input[HEADER_LEN..], direction)?;
        validate_plaintext(&header, &payload, now_ms, max_payload)?;
        Ok(Self { header, payload })
    }
}
