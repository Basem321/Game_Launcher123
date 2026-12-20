//! Pure verification helpers for conservative auto-update: canonical manifest
//! bytes, Ed25519 signature verification against a pinned public key, semver
//! comparison, and SHA-256 verification of a downloaded installer.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PUBKEY_PLACEHOLDER: &str = "REPLACE_ME";
const ALLOWED_URL_PREFIX: &str = "https://github.com/Basem321/Game_Launcher123/releases/download/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestBody {
    pub schema: u32,
    pub version: String,
    pub tag: String,
    pub installer_url: String,
    pub sha256: String,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ManifestFile {
    #[serde(flatten)]
    body: ManifestBody,
    signature: String,
}

/// Canonical signed bytes: `v1` followed by each body field on its own line.
pub fn canonical_bytes(body: &ManifestBody) -> Vec<u8> {
    format!(
        "v1\n{}\n{}\n{}\n{}\n{}\n{}",
        body.schema, body.version, body.tag, body.installer_url, body.sha256, body.notes
    )
    .into_bytes()
}

pub fn parse_version(value: &str) -> Result<(u64, u64, u64), String> {
    let trimmed = value.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let mut nums = [0u64; 3];
    for slot in &mut nums {
        let Some(part) = parts.next() else {
            return Err("version must be major.minor.patch".into());
        };
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err("version must be numeric major.minor.patch".into());
        }
        *slot = part.parse().map_err(|_| "version component overflow")?;
    }
    if parts.next().is_some() {
        return Err("version must have exactly three components".into());
    }
    Ok((nums[0], nums[1], nums[2]))
}

pub fn verify_manifest_bytes(
    pubkey_text: &str,
    raw_manifest: &[u8],
    current_version: &str,
) -> Result<ManifestBody, String> {
    let pubkey_text = pubkey_text.trim();
    if pubkey_text.is_empty() || pubkey_text == PUBKEY_PLACEHOLDER {
        return Err(
            "update public key is a placeholder (assets/data/update_pubkey.txt); auto-update refuses to run until the owner generates a key"
                .into(),
        );
    }
    let key_bytes = URL_SAFE_NO_PAD
        .decode(pubkey_text)
        .map_err(|_| "update public key is not valid base64url".to_owned())?;
    let key_array: [u8; 32] = key_bytes
        .as_slice()
        .try_into()
        .map_err(|_| "update public key must be 32 bytes".to_owned())?;
    let verifying =
        VerifyingKey::from_bytes(&key_array).map_err(|_| "update public key is invalid")?;
    let file: ManifestFile =
        serde_json::from_slice(raw_manifest).map_err(|_| "update manifest is not valid JSON")?;
    if file.body.schema != 1 {
        return Err("update manifest schema is unsupported".into());
    }
    let sig_bytes = URL_SAFE_NO_PAD
        .decode(file.signature.trim())
        .map_err(|_| "update manifest signature is not valid base64url".to_owned())?;
    let sig_array: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| "update manifest signature must be 64 bytes".to_owned())?;
    let signature = Signature::from_bytes(&sig_array);
    verifying
        .verify(&canonical_bytes(&file.body), &signature)
        .map_err(|_| "update manifest signature verification failed".to_owned())?;
    let candidate = parse_version(&file.body.version)?;
    let current = parse_version(current_version)?;
    if candidate <= current {
        return Err(format!(
            "update manifest version {} is not newer than current {} (downgrade refused)",
            file.body.version, current_version
        ));
    }
    if !file.body.installer_url.starts_with(ALLOWED_URL_PREFIX)
        || file.body.installer_url.contains(char::is_whitespace)
    {
        return Err(
            "update installer URL must be an HTTPS GitHub Releases asset of this repository".into(),
        );
    }
    let hash = file.body.sha256.trim().to_ascii_lowercase();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("update manifest sha256 is invalid".into());
    }
    if file.body.sha256 != hash {
        return Err("update manifest sha256 must be lowercase hex".into());
    }
    Ok(file.body)
}

pub fn verify_installer_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let digest = Sha256::digest(bytes);
    let mut actual = String::with_capacity(64);
    for byte in digest {
        actual.push_str(&format!("{byte:02x}"));
    }
    if actual == expected_hex.trim().to_ascii_lowercase() {
        Ok(())
    } else {
        Err("downloaded installer SHA-256 does not match the signed manifest".into())
    }
}
