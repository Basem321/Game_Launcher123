use super::*;
use crate::auto_update_verify::{canonical_bytes, parse_version};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

const KEY_BYTES: [u8; 32] = [7u8; 32];

fn test_key() -> SigningKey {
    SigningKey::from_bytes(&KEY_BYTES)
}

fn pubkey_text() -> String {
    URL_SAFE_NO_PAD.encode(test_key().verifying_key().to_bytes())
}

fn manifest(version: &str, sha: &str, url: &str) -> ManifestBody {
    ManifestBody {
        schema: 1,
        version: version.into(),
        tag: format!("v{version}"),
        installer_url: url.into(),
        sha256: sha.into(),
        notes: "test notes".into(),
    }
}

fn sign_manifest(body: &ManifestBody) -> Vec<u8> {
    let sig = test_key().sign(&canonical_bytes(body));
    serde_json::to_vec(&json!({
        "schema": body.schema,
        "version": body.version,
        "tag": body.tag,
        "installer_url": body.installer_url,
        "sha256": body.sha256,
        "notes": body.notes,
        "signature": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
    }))
    .unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

struct MockFetcher {
    files: HashMap<String, Vec<u8>>,
}

impl UpdateFetcher for MockFetcher {
    fn fetch(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let bytes = self.files.get(url).ok_or("404")?;
        if bytes.len() > max_bytes {
            return Err("too large".into());
        }
        Ok(bytes.clone())
    }
}

const URL: &str = "https://github.com/Basem321/Game_Launcher123/releases/download/v0.2.0/Setup.exe";
const MANIFEST: &str = "https://example.invalid/update_manifest.json";

#[test]
fn valid_manifest_verifies_and_newer_version_is_accepted() {
    let body = manifest("0.2.0", &"a".repeat(64), URL);
    let raw = sign_manifest(&body);
    let verified = verify_manifest_bytes(&pubkey_text(), &raw, "0.1.0").unwrap();
    assert_eq!(verified, body);
}

#[test]
fn tampered_signature_and_tampered_body_are_rejected() {
    let body = manifest("0.2.0", &"a".repeat(64), URL);
    let raw = sign_manifest(&body);
    let mut value: Value = serde_json::from_slice(&raw).unwrap();
    value["notes"] = json!("tampered after signing");
    let tampered = serde_json::to_vec(&value).unwrap();
    assert!(verify_manifest_bytes(&pubkey_text(), &tampered, "0.1.0")
        .unwrap_err()
        .contains("signature"));

    let mut value: Value = serde_json::from_slice(&raw).unwrap();
    let original = value["signature"].as_str().unwrap().to_owned();
    let mut sig = URL_SAFE_NO_PAD.decode(&original).unwrap();
    sig[0] ^= 0x55;
    value["signature"] = json!(URL_SAFE_NO_PAD.encode(sig));
    let tampered = serde_json::to_vec(&value).unwrap();
    assert!(verify_manifest_bytes(&pubkey_text(), &tampered, "0.1.0")
        .unwrap_err()
        .contains("signature"));
}

#[test]
fn wrong_pubkey_placeholder_and_downgrade_are_rejected() {
    let body = manifest("0.2.0", &"a".repeat(64), URL);
    let raw = sign_manifest(&body);
    assert!(verify_manifest_bytes(PUBKEY_PLACEHOLDER, &raw, "0.1.0")
        .unwrap_err()
        .contains("placeholder"));
    let other = SigningKey::from_bytes(&[9u8; 32]);
    let other_pub = URL_SAFE_NO_PAD.encode(other.verifying_key().to_bytes());
    assert!(verify_manifest_bytes(&other_pub, &raw, "0.1.0")
        .unwrap_err()
        .contains("signature"));
    // Same or older version is a downgrade attempt.
    assert!(verify_manifest_bytes(&pubkey_text(), &raw, "0.2.0")
        .unwrap_err()
        .contains("downgrade"));
    assert!(verify_manifest_bytes(&pubkey_text(), &raw, "0.3.0")
        .unwrap_err()
        .contains("downgrade"));
}

#[test]
fn installer_hash_mismatch_is_rejected_and_confirmation_is_required() {
    let installer = b"fake-installer-bytes".to_vec();
    let good_sha = sha256_hex(&installer);
    let body = manifest("0.2.0", &good_sha, URL);
    let manifest_url = "https://example.invalid/m.json";
    let fetcher = MockFetcher {
        files: HashMap::from([
            (manifest_url.to_owned(), sign_manifest(&body)),
            (URL.to_owned(), installer.clone()),
        ]),
    };
    assert!(verify_installer_sha256(&installer, &"0".repeat(64)).is_err());
    let dir = std::env::temp_dir().join(format!("radial-update-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    assert!(
        stage_with(&fetcher, &pubkey_text(), "0.1.0", manifest_url, &dir, false)
            .unwrap_err()
            .contains("confirmation")
    );
    let staged = stage_with(&fetcher, &pubkey_text(), "0.1.0", manifest_url, &dir, true).unwrap();
    assert_eq!(staged["installed"], false);
    assert!(dir
        .join("updates")
        .join("current")
        .join("Setup.exe")
        .is_file());

    // Wrong hash: same manifest URL, different installer bytes.
    let bad_fetcher = MockFetcher {
        files: HashMap::from([
            (manifest_url.to_owned(), sign_manifest(&body)),
            (URL.to_owned(), b"different-installer".to_vec()),
        ]),
    };
    assert!(stage_with(
        &bad_fetcher,
        &pubkey_text(),
        "0.1.0",
        manifest_url,
        &dir,
        true
    )
    .unwrap_err()
    .contains("SHA-256"));

    // Staging a newer version keeps the previous installer for rollback.
    let installer2 = b"fake-installer-v3".to_vec();
    let body2 = manifest("0.3.0", &sha256_hex(&installer2), URL);
    let fetcher2 = MockFetcher {
        files: HashMap::from([
            (manifest_url.to_owned(), sign_manifest(&body2)),
            (URL.to_owned(), installer2.clone()),
        ]),
    };
    let staged2 = stage_with(&fetcher2, &pubkey_text(), "0.2.0", manifest_url, &dir, true).unwrap();
    assert!(staged2["previousInstaller"].as_str().is_some());
    assert_eq!(
        fs::read(dir.join("updates").join("previous").join("Setup.exe")).unwrap(),
        installer
    );
    assert_eq!(
        fs::read(dir.join("updates").join("current").join("Setup.exe")).unwrap(),
        installer2
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn check_only_never_downloads_the_installer() {
    let installer = b"never-fetched".to_vec();
    let body = manifest("0.2.0", &sha256_hex(&installer), URL);
    let fetcher = MockFetcher {
        files: HashMap::from([(MANIFEST.to_owned(), sign_manifest(&body))]),
    };
    let found = check_with(&fetcher, &pubkey_text(), "0.1.0", MANIFEST).unwrap();
    assert_eq!(found.version, "0.2.0");
    assert!(parse_version("v1.2.3").is_ok());
    assert!(parse_version("1.2").is_err());
    assert!(!load_settings(std::path::Path::new("Z://nonexistent-dir")).auto_update_check);
}
