//! Signs auto-update manifests with Ed25519. The private key is read ONLY
//! from the RADIAL_UPDATE_SIGNING_KEY environment variable (base64url,
//! 32-byte seed or 64-byte keypair); it is never read from or written to
//! the repository and never printed.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use serde::Deserialize;
use std::env;

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
struct ManifestBody {
    schema: u32,
    version: String,
    tag: String,
    installer_url: String,
    sha256: String,
    notes: String,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct ManifestFile {
    #[serde(flatten)]
    body: ManifestBody,
    #[serde(default)]
    signature: String,
}

/// Canonical signed bytes: `v1` followed by each body field on its own line.
fn canonical_bytes(body: &ManifestBody) -> Vec<u8> {
    format!(
        "v1\n{}\n{}\n{}\n{}\n{}\n{}",
        body.schema, body.version, body.tag, body.installer_url, body.sha256, body.notes
    )
    .into_bytes()
}

fn signing_key() -> Result<SigningKey, String> {
    let raw = env::var("RADIAL_UPDATE_SIGNING_KEY")
        .map_err(|_| "RADIAL_UPDATE_SIGNING_KEY is not set".to_owned())?;
    let bytes = URL_SAFE_NO_PAD
        .decode(raw.trim())
        .map_err(|_| "RADIAL_UPDATE_SIGNING_KEY is not valid base64url".to_owned())?;
    let seed: [u8; 32] = match bytes.len() {
        32 => bytes.as_slice().try_into().expect("length checked"),
        64 => bytes[..32].try_into().expect("length checked"),
        _ => return Err("RADIAL_UPDATE_SIGNING_KEY must decode to 32 or 64 bytes".into()),
    };
    Ok(SigningKey::from_bytes(&seed))
}

fn run(args: &[String]) -> Result<String, String> {
    let key = signing_key()?;
    let public = URL_SAFE_NO_PAD.encode(key.verifying_key().to_bytes());
    match args.first().map(String::as_str) {
        Some("pubkey") => Ok(public),
        Some("sign") => {
            let path = args
                .get(1)
                .ok_or("usage: release-sign sign <manifest.json> | pubkey")?;
            let raw = std::fs::read_to_string(path).map_err(|e| format!("read manifest: {e}"))?;
            let file: ManifestFile =
                serde_json::from_str(&raw).map_err(|e| format!("parse manifest: {e}"))?;
            let signature = key.sign(&canonical_bytes(&file.body));
            let signed = ManifestFile {
                body: file.body,
                signature: URL_SAFE_NO_PAD.encode(signature.to_bytes()),
            };
            let json = serde_json::to_string_pretty(&signed).map_err(|e| e.to_string())?;
            std::fs::write(path, &json).map_err(|e| format!("write manifest: {e}"))?;
            Ok(format!("signed {} with public key {}", path, public))
        }
        _ => Err("usage: release-sign sign <manifest.json> | pubkey".into()),
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(output) => println!("{output}"),
        Err(error) => {
            eprintln!("release-sign: {error}");
            std::process::exit(2);
        }
    }
}
