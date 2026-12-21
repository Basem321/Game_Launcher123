//! Online media service configuration, per-install id and status commands.
//!
//! No secret lives here. The Worker URL is public: a compile-time default
//! baked through `RADIAL_MEDIA_PROXY_URL`, a runtime env override, or a
//! `MediaProxyUrl` settings override (installer/developer). The install id is
//! a random privacy hint sent as `X-Radial-Install-Id`, never an auth token.

use crate::launcher_settings::data_dir;
use radial_media::online::{
    generate_install_id, normalize_worker_url, valid_install_id, OnlineMediaConfig,
    DEFAULT_WORKER_URL,
};
use radial_media::time::{Clock, SystemClock};
use radial_media::worker_client::CircuitBreaker;
use std::path::Path;

const INSTALL_ID_FILE: &str = "install_id.txt";

/// URL precedence: settings override > runtime env > compile-time default.
/// Invalid values are skipped (an invalid override never disables a valid
/// lower layer, and an all-invalid chain yields empty = online source off).
pub(crate) fn resolve_worker_url(settings: &str, env: &str, compiled: &str) -> String {
    [settings, env, compiled]
        .iter()
        .map(|raw| normalize_worker_url(raw))
        .find(|url| !url.is_empty())
        .unwrap_or_default()
}

fn read_settings_object(dir: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    std::fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
}

fn read_install_id(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(dir.join(INSTALL_ID_FILE)).ok()?;
    let value = raw.trim().to_owned();
    valid_install_id(&value).then_some(value)
}

fn load_or_create_install_id(dir: &Path) -> String {
    if let Some(existing) = read_install_id(dir) {
        return existing;
    }
    let fresh = generate_install_id();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(INSTALL_ID_FILE), &fresh);
    fresh
}

pub(crate) fn load_online_config_readonly_in(dir: &Path) -> OnlineMediaConfig {
    load_online_config_inner(dir, false)
}

pub(crate) fn load_online_config_in(dir: &Path, create_install_id: bool) -> OnlineMediaConfig {
    load_online_config_inner(dir, create_install_id)
}

fn load_online_config_inner(dir: &Path, create_install_id: bool) -> OnlineMediaConfig {
    let object = read_settings_object(dir);
    let enabled = object
        .as_ref()
        .and_then(|obj| obj.get("OnlineMediaEnabled"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let settings_url = object
        .as_ref()
        .and_then(|obj| obj.get("MediaProxyUrl"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let env_url = std::env::var("RADIAL_MEDIA_PROXY_URL").unwrap_or_default();
    let worker_url = resolve_worker_url(settings_url, &env_url, DEFAULT_WORKER_URL);
    let install_id = if create_install_id {
        load_or_create_install_id(dir)
    } else {
        read_install_id(dir).unwrap_or_default()
    };
    OnlineMediaConfig {
        enabled,
        worker_url,
        install_id,
    }
}

/// Production configuration used by the resolver, search and status commands.
pub(crate) fn load_online_config() -> OnlineMediaConfig {
    load_online_config_in(&data_dir(), true)
}

pub(crate) fn reset_install_id_in(dir: &Path) -> String {
    let fresh = generate_install_id();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(INSTALL_ID_FILE), &fresh);
    fresh
}

/// True only when the hidden developer own-key path is explicitly enabled.
pub(crate) fn developer_keys_enabled() -> bool {
    std::env::var("RADIAL_MEDIA_DEV_OWN_KEYS")
        .map(|value| value.trim() == "1")
        .unwrap_or(false)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaServiceStatus {
    pub online_enabled: bool,
    pub worker_configured: bool,
    pub worker_host: String,
    pub install_id_tail: String,
    pub circuit_open: bool,
}

pub(crate) fn status_from_config(config: &OnlineMediaConfig) -> MediaServiceStatus {
    let worker_host = config
        .worker_url
        .split("://")
        .nth(1)
        .unwrap_or("")
        .to_owned();
    let chars: Vec<char> = config.install_id.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    let circuit_open = CircuitBreaker::global().is_open(SystemClock.now_unix_ms());
    MediaServiceStatus {
        online_enabled: config.enabled,
        worker_configured: !config.worker_url.is_empty(),
        worker_host,
        install_id_tail: tail,
        circuit_open,
    }
}

#[tauri::command]
pub async fn get_media_service_status() -> Result<MediaServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(|| status_from_config(&load_online_config()))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn reset_media_install_id() -> Result<MediaServiceStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let _tx = crate::settings_tx::lock_settings_transaction()?;
        let dir = data_dir();
        reset_install_id_in(&dir);
        Ok::<MediaServiceStatus, String>(status_from_config(&load_online_config_in(&dir, false)))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
#[path = "media_online_tests.rs"]
mod tests;
