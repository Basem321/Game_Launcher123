//! Fixed-size authenticated handshake frames layered before RNP1 packets.
//!
//! Request and response frames are XChaCha20-Poly1305 sealed under keys
//! derived from the client's static X25519 key and the relay's static key.
//! Session keys add two ephemeral-static Diffie-Hellman results. Unknown
//! clients fail authentication and the relay sends no response.

use super::identity::{
    derive_hs_key, derive_session_keys, diffie_hellman, random_bytes, random_secret,
    ClientIdentity, ServerIdentity, SessionKeys,
};
use crate::error::{EngineError, Result};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use x25519_dalek::{PublicKey, StaticSecret};

pub const MAX_HANDSHAKE_SKEW_MS: u64 = 30_000;
pub const REQUEST_BYTES: usize = 128;
pub const RESPONSE_BYTES: usize = 184;
const REQ_AAD: usize = 108;
const RESP_AAD: usize = 164;
const REQ_MAGIC: &[u8; 4] = b"RLH1";
const RESP_MAGIC: &[u8; 4] = b"RLH2";
const REQ_PLAIN: &[u8; 4] = b"RLH1";
const RESP_PLAIN: &[u8; 4] = b"RLH2";

#[derive(Clone)]
pub struct ClientHandshakeState {
    pub session_id: u64,
    pub timestamp_ms: u64,
    pub request_nonce: [u8; 24],
    client_ephemeral_secret: [u8; 32],
    static_shared: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedRequest {
    pub client_public: [u8; 32],
    pub client_ephemeral: [u8; 32],
    pub session_id: u64,
    pub timestamp_ms: u64,
    pub nonce: [u8; 24],
}

pub struct AcceptedRequest {
    pub response: Vec<u8>,
    pub keys: SessionKeys,
}

fn invalid(message: &str) -> EngineError {
    EngineError::new("InvalidHandshake", message)
}

fn seal_frame(
    key: &[u8; 32],
    nonce: &[u8; 24],
    plain: &[u8; 4],
    frame: &mut [u8],
    aad_len: usize,
) -> Result<()> {
    let cipher = XChaCha20Poly1305::new(key.into());
    let sealed = cipher
        .encrypt(
            &XNonce::from(*nonce),
            Payload {
                msg: plain,
                aad: &frame[..aad_len],
            },
        )
        .map_err(|_| EngineError::new("EncryptionFailed", "handshake encryption failed"))?;
    if sealed.len() != frame.len() - aad_len {
        return Err(EngineError::new(
            "EncryptionFailed",
            "handshake frame produced an unexpected size",
        ));
    }
    frame[aad_len..].copy_from_slice(&sealed);
    Ok(())
}

fn open_frame(key: &[u8; 32], nonce: [u8; 24], input: &[u8], aad_len: usize) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(key.into());
    cipher
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &input[aad_len..],
                aad: &input[..aad_len],
            },
        )
        .map_err(|_| {
            EngineError::new(
                "HandshakeAuthFailed",
                "handshake frame authentication failed",
            )
        })
}

pub fn build_request(
    identity: &ClientIdentity,
    server_public: &[u8; 32],
    session_id: u64,
    now_ms: u64,
) -> Result<(ClientHandshakeState, Vec<u8>)> {
    if session_id == 0 {
        return Err(invalid("handshake session ID cannot be zero"));
    }
    let static_shared = diffie_hellman(&identity.secret_bytes(), server_public)?;
    let ephemeral = StaticSecret::from(random_secret()?);
    let client_ephemeral = PublicKey::from(&ephemeral).to_bytes();
    let mut nonce = [0u8; 24];
    random_bytes(&mut nonce)?;
    let request_key = derive_hs_key(&static_shared, b"handshake-request")?;
    let mut frame = vec![0u8; REQUEST_BYTES];
    frame[0..4].copy_from_slice(REQ_MAGIC);
    frame[4..36].copy_from_slice(&identity.public_key());
    frame[36..68].copy_from_slice(&client_ephemeral);
    frame[68..76].copy_from_slice(&session_id.to_be_bytes());
    frame[76..84].copy_from_slice(&now_ms.to_be_bytes());
    frame[84..108].copy_from_slice(&nonce);
    seal_frame(&request_key, &nonce, REQ_PLAIN, &mut frame, REQ_AAD)?;
    let state = ClientHandshakeState {
        session_id,
        timestamp_ms: now_ms,
        request_nonce: nonce,
        client_ephemeral_secret: ephemeral.to_bytes(),
        static_shared,
    };
    Ok((state, frame))
}

pub fn parse_request(input: &[u8]) -> Result<ParsedRequest> {
    if input.len() != REQUEST_BYTES || &input[0..4] != REQ_MAGIC {
        return Err(invalid("handshake request frame is invalid"));
    }
    let session_id = u64::from_be_bytes(input[68..76].try_into().expect("fixed slice"));
    if session_id == 0 {
        return Err(invalid("handshake session ID cannot be zero"));
    }
    Ok(ParsedRequest {
        client_public: array32(&input[4..36]),
        client_ephemeral: array32(&input[36..68]),
        session_id,
        timestamp_ms: u64::from_be_bytes(input[76..84].try_into().expect("fixed slice")),
        nonce: array24(&input[84..108]),
    })
}

pub fn validate_clock(timestamp_ms: u64, now_ms: u64) -> Result<()> {
    if timestamp_ms.abs_diff(now_ms) > MAX_HANDSHAKE_SKEW_MS {
        return Err(EngineError::new(
            "InvalidTimestamp",
            "handshake timestamp is outside the accepted clock skew",
        ));
    }
    Ok(())
}

/// Tries one relay static identity. During rotation the relay tries the
/// current key and then the optional previous key.
pub fn accept_request(
    input: &[u8],
    parsed: &ParsedRequest,
    server: &ServerIdentity,
    now_ms: u64,
) -> Result<AcceptedRequest> {
    if input.len() != REQUEST_BYTES || &input[0..4] != REQ_MAGIC {
        return Err(invalid("handshake request frame is invalid"));
    }
    validate_clock(parsed.timestamp_ms, now_ms)?;
    let static_shared = diffie_hellman(&server.secret_bytes(), &parsed.client_public)?;
    let request_key = derive_hs_key(&static_shared, b"handshake-request")?;
    let opened = open_frame(&request_key, parsed.nonce, input, REQ_AAD)?;
    if opened.as_slice() != REQ_PLAIN {
        return Err(EngineError::new(
            "HandshakeAuthFailed",
            "handshake request plaintext is invalid",
        ));
    }
    let ephemeral = StaticSecret::from(random_secret()?);
    let server_ephemeral = PublicKey::from(&ephemeral).to_bytes();
    let shared_a = diffie_hellman(&server.secret_bytes(), &parsed.client_ephemeral)?;
    let shared_b = diffie_hellman(&ephemeral.to_bytes(), &parsed.client_public)?;
    let keys = derive_session_keys(
        &static_shared,
        &shared_a,
        &shared_b,
        parsed.session_id,
        &parsed.nonce,
    )?;
    let response_key = derive_hs_key(&static_shared, b"handshake-response")?;
    let mut response_nonce = [0u8; 24];
    random_bytes(&mut response_nonce)?;
    let mut frame = vec![0u8; RESPONSE_BYTES];
    frame[0..4].copy_from_slice(RESP_MAGIC);
    frame[4..36].copy_from_slice(&parsed.client_public);
    frame[36..68].copy_from_slice(&parsed.client_ephemeral);
    frame[68..100].copy_from_slice(&server_ephemeral);
    frame[100..108].copy_from_slice(&parsed.session_id.to_be_bytes());
    frame[108..132].copy_from_slice(&parsed.nonce);
    frame[132..140].copy_from_slice(&now_ms.to_be_bytes());
    frame[140..164].copy_from_slice(&response_nonce);
    seal_frame(
        &response_key,
        &response_nonce,
        RESP_PLAIN,
        &mut frame,
        RESP_AAD,
    )?;
    Ok(AcceptedRequest {
        response: frame,
        keys,
    })
}

pub fn complete_response(
    state: &ClientHandshakeState,
    identity: &ClientIdentity,
    server_public: &[u8; 32],
    input: &[u8],
    now_ms: u64,
) -> Result<SessionKeys> {
    if input.len() != RESPONSE_BYTES || &input[0..4] != RESP_MAGIC {
        return Err(invalid("handshake response frame is invalid"));
    }
    let timestamp_ms = u64::from_be_bytes(input[132..140].try_into().expect("fixed slice"));
    validate_clock(timestamp_ms, now_ms)?;
    if input[4..36] != identity.public_key()
        || input[100..108] != state.session_id.to_be_bytes()
        || input[108..132] != state.request_nonce
    {
        return Err(EngineError::new(
            "HandshakeMismatch",
            "handshake response does not match the request",
        ));
    }
    let response_key = derive_hs_key(&state.static_shared, b"handshake-response")?;
    let opened = open_frame(&response_key, array24(&input[140..164]), input, RESP_AAD)?;
    if opened.as_slice() != RESP_PLAIN {
        return Err(EngineError::new(
            "HandshakeAuthFailed",
            "handshake response plaintext is invalid",
        ));
    }
    let server_ephemeral = array32(&input[68..100]);
    let shared_a = diffie_hellman(&state.client_ephemeral_secret, server_public)?;
    let shared_b = diffie_hellman(&identity.secret_bytes(), &server_ephemeral)?;
    derive_session_keys(
        &state.static_shared,
        &shared_a,
        &shared_b,
        state.session_id,
        &state.request_nonce,
    )
}

fn array32(slice: &[u8]) -> [u8; 32] {
    slice.try_into().expect("validated 32-byte slice")
}

fn array24(slice: &[u8]) -> [u8; 24] {
    slice.try_into().expect("validated 24-byte slice")
}
