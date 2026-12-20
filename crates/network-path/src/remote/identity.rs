//! Static X25519 identities and HKDF session-key derivation for the relay.

use super::keys::encode_key;
use crate::error::{EngineError, Result};
use hkdf::Hkdf;
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

const PROTOCOL_SALT: &[u8] = b"radial-relay-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionKeys {
    pub session_id: u64,
    pub client_to_relay: [u8; 32],
    pub relay_to_client: [u8; 32],
}

macro_rules! identity_type {
    ($name:ident, $label:literal) => {
        #[derive(Clone)]
        pub struct $name {
            secret: [u8; 32],
            public: [u8; 32],
        }

        impl $name {
            pub fn from_secret(secret: [u8; 32]) -> Self {
                let secret = StaticSecret::from(secret);
                let public = PublicKey::from(&secret).to_bytes();
                Self {
                    secret: secret.to_bytes(),
                    public,
                }
            }

            pub fn generate() -> Result<Self> {
                Ok(Self::from_secret(random_secret()?))
            }

            pub fn from_encoded(encoded: &str) -> Result<Self> {
                Ok(Self::from_secret(super::keys::decode_key(encoded)?))
            }

            pub fn public_key(&self) -> [u8; 32] {
                self.public
            }

            pub fn public_key_encoded(&self) -> String {
                encode_key(&self.public)
            }

            pub fn secret_bytes(&self) -> [u8; 32] {
                self.secret
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str($label)
            }
        }
    };
}

identity_type!(ClientIdentity, "ClientIdentity(redacted)");
identity_type!(ServerIdentity, "ServerIdentity(redacted)");

pub(super) fn diffie_hellman(secret: &[u8; 32], peer: &[u8; 32]) -> Result<[u8; 32]> {
    let secret = StaticSecret::from(*secret);
    let shared = secret.diffie_hellman(&PublicKey::from(*peer));
    let bytes = shared.to_bytes();
    if bytes.iter().all(|byte| *byte == 0) {
        return Err(EngineError::new(
            "HandshakeKeyRejected",
            "X25519 key exchange produced a non-contributory shared secret",
        ));
    }
    Ok(bytes)
}

pub(super) fn derive_hs_key(static_shared: &[u8; 32], label: &[u8]) -> Result<[u8; 32]> {
    let hkdf = Hkdf::<Sha256>::new(Some(PROTOCOL_SALT), static_shared);
    let mut out = [0u8; 32];
    hkdf.expand(label, &mut out)
        .map_err(|_| EngineError::new("KeyDerivationFailed", "HKDF expansion failed"))?;
    Ok(out)
}

pub(super) fn derive_session_keys(
    static_shared: &[u8; 32],
    shared_a: &[u8; 32],
    shared_b: &[u8; 32],
    session_id: u64,
    request_nonce: &[u8; 24],
) -> Result<SessionKeys> {
    let mut ikm = [0u8; 96];
    ikm[0..32].copy_from_slice(static_shared);
    ikm[32..64].copy_from_slice(shared_a);
    ikm[64..96].copy_from_slice(shared_b);
    let mut salt = [0u8; 32];
    salt[0..8].copy_from_slice(&session_id.to_be_bytes());
    salt[8..32].copy_from_slice(request_nonce);
    let hkdf = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut client_to_relay = [0u8; 32];
    let mut relay_to_client = [0u8; 32];
    hkdf.expand(b"client-to-relay", &mut client_to_relay)
        .map_err(|_| EngineError::new("KeyDerivationFailed", "HKDF expansion failed"))?;
    hkdf.expand(b"relay-to-client", &mut relay_to_client)
        .map_err(|_| EngineError::new("KeyDerivationFailed", "HKDF expansion failed"))?;
    if client_to_relay == relay_to_client {
        return Err(EngineError::new(
            "KeyDerivationFailed",
            "directional session keys must differ",
        ));
    }
    Ok(SessionKeys {
        session_id,
        client_to_relay,
        relay_to_client,
    })
}

pub(super) fn random_secret() -> Result<[u8; 32]> {
    let mut bytes = [0u8; 32];
    random_bytes(&mut bytes)?;
    Ok(bytes)
}

pub(super) fn random_bytes(buffer: &mut [u8]) -> Result<()> {
    getrandom::fill(buffer)
        .map_err(|_| EngineError::new("RandomnessFailed", "OS randomness was unavailable"))
}
