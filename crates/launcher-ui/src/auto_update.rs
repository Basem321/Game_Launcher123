//! Conservative auto-update: check-only by default behind `auto_update_check`
//! (new file `auto_update.json`, default false). Manifests are fetched over
//! HTTPS from GitHub Releases and verified with Ed25519 against
//! `assets/data/update_pubkey.txt`; installers are verified by SHA-256 and
//! only staged after explicit user confirmation. Nothing is ever installed
//! or executed silently, and the previous staged installer is kept.

pub use crate::auto_update_verify::{
    verify_installer_sha256, verify_manifest_bytes, ManifestBody, PUBKEY_PLACEHOLDER,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const SETTINGS_FILE: &str = "auto_update.json";
pub const PUBKEY_TEXT: &str = include_str!("../../../assets/data/update_pubkey.txt");
pub const MANIFEST_URL: &str =
    "https://github.com/Basem321/Game_Launcher123/releases/latest/download/update_manifest.json";
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_INSTALLER_BYTES: usize = 250 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoUpdateSettings {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub auto_update_check: bool,
}

fn schema_version() -> u32 {
    1
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SETTINGS_FILE)
}

pub fn load_settings(data_dir: &Path) -> AutoUpdateSettings {
    let raw = match fs::read_to_string(settings_path(data_dir)) {
        Ok(raw) => raw,
        Err(_) => {
            return AutoUpdateSettings {
                schema_version: 1,
                auto_update_check: false,
            }
        }
    };
    serde_json::from_str(&raw).unwrap_or(AutoUpdateSettings {
        schema_version: 1,
        auto_update_check: false,
    })
}

pub trait UpdateFetcher {
    fn fetch(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String>;
}

pub struct HttpsFetcher;

impl UpdateFetcher for HttpsFetcher {
    fn fetch(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        if !url.starts_with("https://") {
            return Err("auto-update only fetches HTTPS URLs".into());
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(60))
            .build();
        let response = agent
            .get(url)
            .call()
            .map_err(|error| format!("update fetch failed: {error}"))?;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take((max_bytes + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("update download failed: {error}"))?;
        if bytes.len() > max_bytes {
            return Err("update download exceeds the size limit".into());
        }
        Ok(bytes)
    }
}

pub fn check_with(
    fetcher: &dyn UpdateFetcher,
    pubkey_text: &str,
    current_version: &str,
    manifest_url: &str,
) -> Result<ManifestBody, String> {
    let raw = fetcher.fetch(manifest_url, MAX_MANIFEST_BYTES)?;
    verify_manifest_bytes(pubkey_text, &raw, current_version)
}

pub fn staging_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updates")
}

/// Stages a verified installer only when `confirmed` is true. The previous
/// staged installer is preserved under `updates/previous/Setup.exe`.
pub fn stage_with(
    fetcher: &dyn UpdateFetcher,
    pubkey_text: &str,
    current_version: &str,
    manifest_url: &str,
    data_dir: &Path,
    confirmed: bool,
) -> Result<Value, String> {
    if !confirmed {
        return Err(
            "explicit user confirmation is required before downloading or staging an update".into(),
        );
    }
    let body = check_with(fetcher, pubkey_text, current_version, manifest_url)?;
    let installer = fetcher.fetch(&body.installer_url, MAX_INSTALLER_BYTES)?;
    verify_installer_sha256(&installer, &body.sha256)?;
    let root = staging_dir(data_dir);
    let current = root.join("current").join("Setup.exe");
    let previous = root.join("previous").join("Setup.exe");
    if current.is_file() {
        fs::create_dir_all(root.join("previous")).map_err(|e| format!("staging failed: {e}"))?;
        fs::copy(&current, &previous)
            .map_err(|e| format!("keeping previous installer failed: {e}"))?;
    }
    fs::create_dir_all(root.join("current")).map_err(|e| format!("staging failed: {e}"))?;
    fs::write(&current, &installer).map_err(|e| format!("staging failed: {e}"))?;
    let record = json!({
        "version": body.version,
        "tag": body.tag,
        "sha256": body.sha256,
        "installer": current.to_string_lossy(),
        "previousInstaller": if previous.is_file() { Some(previous.to_string_lossy().to_string()) } else { None },
        "installed": false,
        "note": "Staged only; the installer is never executed silently. Run Setup.exe yourself after review.",
    });
    fs::write(
        root.join("staged.json"),
        serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("staging record failed: {e}"))?;
    Ok(record)
}

fn status_sync() -> Value {
    let dir = crate::launcher_settings::data_dir();
    let settings = load_settings(&dir);
    let placeholder = PUBKEY_TEXT.trim() == PUBKEY_PLACEHOLDER;
    let staged = fs::read_to_string(staging_dir(&dir).join("staged.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    json!({
        "autoUpdateCheck": settings.auto_update_check,
        "currentVersion": env!("CARGO_PKG_VERSION"),
        "publicKeyPlaceholder": placeholder,
        "manifestUrl": MANIFEST_URL,
        "staged": staged,
        "note": "Check-only by default. Updates are fetched over HTTPS, verified (Ed25519 manifest + SHA-256 installer), and only staged after explicit confirmation; never installed silently.",
    })
}

#[tauri::command]
pub async fn auto_update_status() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(status_sync)
        .await
        .map_err(|error| format!("auto-update status task failed: {error}"))
}

fn check_sync() -> Result<Value, String> {
    let dir = crate::launcher_settings::data_dir();
    let settings = load_settings(&dir);
    if !settings.auto_update_check {
        return Err("auto_update_check is disabled in auto_update.json".into());
    }
    let body = check_with(
        &HttpsFetcher,
        PUBKEY_TEXT,
        env!("CARGO_PKG_VERSION"),
        MANIFEST_URL,
    )?;
    Ok(json!({
        "available": true,
        "manifest": body,
        "downloaded": false,
        "note": "Check-only: nothing was downloaded or installed. Staging requires explicit confirmation.",
    }))
}

#[tauri::command]
pub async fn auto_update_check_now() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(check_sync)
        .await
        .map_err(|error| format!("auto-update check task failed: {error}"))?
}

#[tauri::command]
pub async fn auto_update_stage_update(confirmed: bool) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = crate::launcher_settings::data_dir();
        let settings = load_settings(&dir);
        if !settings.auto_update_check {
            return Err("auto_update_check is disabled in auto_update.json".into());
        }
        stage_with(
            &HttpsFetcher,
            PUBKEY_TEXT,
            env!("CARGO_PKG_VERSION"),
            MANIFEST_URL,
            &dir,
            confirmed,
        )
    })
    .await
    .map_err(|error| format!("auto-update stage task failed: {error}"))?
}

/// Rollback: restores the previous staged installer over the current one.
#[tauri::command]
pub async fn auto_update_rollback() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let dir = crate::launcher_settings::data_dir();
        let root = staging_dir(&dir);
        let current = root.join("current").join("Setup.exe");
        let previous = root.join("previous").join("Setup.exe");
        if !previous.is_file() {
            return Err("no previous staged installer is available for rollback".into());
        }
        fs::create_dir_all(root.join("current")).map_err(|e| format!("rollback failed: {e}"))?;
        fs::copy(&previous, &current).map_err(|e| format!("rollback failed: {e}"))?;
        Ok(json!({
            "restored": current.to_string_lossy(),
            "from": previous.to_string_lossy(),
            "note": "Previous installer restored over the staged installer; nothing was executed.",
        }))
    })
    .await
    .map_err(|error| format!("auto-update rollback task failed: {error}"))?
}

#[cfg(test)]
#[path = "auto_update_tests.rs"]
mod tests;
