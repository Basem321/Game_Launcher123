//! XChaCha20-Poly1305 with bounded two-key rotation and directional nonces.

use super::header::Header;
use crate::error::{EngineError, Result};
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Direction {
    ClientToPeer = 1,
    PeerToClient = 2,
}

pub struct Keyring {
    current: u16,
    primary: XChaCha20Poly1305,
    previous: Option<(u16, XChaCha20Poly1305)>,
}

impl Keyring {
    pub fn new(key: [u8; 32]) -> Self {
        Self {
            current: 1,
            primary: XChaCha20Poly1305::new((&key).into()),
            previous: None,
        }
    }

    pub fn with_previous(current: [u8; 32], previous: [u8; 32]) -> Self {
        let mut ring = Self::new(current);
        ring.current = 2;
        ring.previous = Some((1, XChaCha20Poly1305::new((&previous).into())));
        ring
    }

    /// Promote a new current key and retain exactly one previous key.
    pub fn rotate(&mut self, key: [u8; 32]) {
        let next_id = if self.current == u16::MAX {
            1
        } else {
            self.current.saturating_add(1)
        };
        let replacement = XChaCha20Poly1305::new((&key).into());
        let previous_cipher = std::mem::replace(&mut self.primary, replacement);
        self.previous = Some((self.current, previous_cipher));
        self.current = next_id;
    }

    pub fn seal(
        &self,
        header: &mut Header,
        mut plain: Vec<u8>,
        direction: Direction,
    ) -> Result<Vec<u8>> {
        header.key_id = self.current;
        let aad = header.encode();
        let nonce = nonce(direction, header.session_id, header.sequence);
        self.primary
            .encrypt_in_place(&nonce, &aad, &mut plain)
            .map_err(|_| EngineError::new("EncryptionFailed", "AEAD encryption failed"))?;
        let mut out = Vec::with_capacity(aad.len() + plain.len());
        out.extend(aad);
        out.append(&mut plain);
        Ok(out)
    }

    pub fn open(&self, header: &Header, input: &[u8], direction: Direction) -> Result<Vec<u8>> {
        let cipher = if header.key_id == self.current {
            &self.primary
        } else if self
            .previous
            .as_ref()
            .is_some_and(|(id, _)| *id == header.key_id)
        {
            &self.previous.as_ref().unwrap().1
        } else {
            return Err(EngineError::new(
                "UnknownKey",
                "packet key ID is not configured",
            ));
        };
        let mut body = input.to_vec();
        let aad = header.encode();
        let nonce = nonce(direction, header.session_id, header.sequence);
        cipher
            .decrypt_in_place(&nonce, &aad, &mut body)
            .map_err(|_| {
                EngineError::new("AuthenticationFailed", "packet authentication failed")
            })?;
        Ok(body)
    }
}

fn nonce(direction: Direction, session_id: u64, sequence: u64) -> XNonce {
    let mut bytes = [0u8; 24];
    bytes[0..4].copy_from_slice(&(direction as u32).to_be_bytes());
    bytes[4..12].copy_from_slice(&session_id.to_be_bytes());
    bytes[12..20].copy_from_slice(&sequence.to_be_bytes());
    bytes[20..24].copy_from_slice(&0u32.to_be_bytes());
    XNonce::from(bytes)
}

pub fn random_session_id() -> Result<u64> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|_| EngineError::new("RandomnessFailed", "OS randomness was unavailable"))?;
    let id = u64::from_be_bytes(bytes);
    if id == 0 {
        Ok(1)
    } else {
        Ok(id)
    }
}
