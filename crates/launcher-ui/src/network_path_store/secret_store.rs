//! DPAPI-protected SOCKS5 secret storage; values are never returned.

use crate::media_dpapi::protect_dpapi;
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

const SECRETS_SCHEMA_VERSION: u32 = 1;
const DPAPI_PREFIX: &str = "dpapi:v1:";

fn valid_secret_ref(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn valid_credential(value: &str, max_bytes: usize, allow_empty: bool) -> bool {
    (allow_empty || !value.is_empty())
        && value.len() <= max_bytes
        && !value.chars().any(char::is_control)
}

/// Store DPAPI-protected SOCKS5 credentials under `secret_ref`. Returns no
/// secret material; unknown fields in the secrets file are preserved.
pub fn set_secret_to(
    secrets_file: &Path,
    secret_ref: &str,
    username: Option<&str>,
    password: &str,
) -> Result<(), String> {
    if !valid_secret_ref(secret_ref) {
        return Err("secret reference must be 1-64 ASCII letters, digits, '-' or '_'".into());
    }
    if !valid_credential(password, 255, false) {
        return Err("password must be 1-255 non-control bytes".into());
    }
    let username = username.map(str::trim).filter(|value| !value.is_empty());
    if let Some(name) = username {
        if !valid_credential(name, 255, false) {
            return Err("username must be 1-255 non-control bytes".into());
        }
    }
    let protected_password =
        protect_dpapi(password).ok_or_else(|| "DPAPI protection failed".to_owned())?;
    if !protected_password.starts_with(DPAPI_PREFIX) {
        return Err("DPAPI output prefix is invalid".into());
    }
    let protected_username = match username {
        Some(name) => {
            Some(protect_dpapi(name).ok_or_else(|| "DPAPI protection failed".to_owned())?)
        }
        None => None,
    };
    crate::json_store::update_json_object(secrets_file, |object| {
        if let Some(version) = object.get("schema_version") {
            if version.as_u64() != Some(u64::from(SECRETS_SCHEMA_VERSION)) {
                return Err("network_path_secrets.json schema version is unsupported".into());
            }
        }
        object.insert(
            "schema_version".into(),
            Value::Number(SECRETS_SCHEMA_VERSION.into()),
        );
        let secrets = object
            .entry("secrets")
            .or_insert_with(|| Value::Object(Map::new()));
        let secrets = secrets
            .as_object_mut()
            .ok_or_else(|| "network_path_secrets.json secrets field is not an object".to_owned())?;
        let entry = secrets
            .entry(secret_ref)
            .or_insert_with(|| Value::Object(Map::new()));
        let entry = entry
            .as_object_mut()
            .ok_or_else(|| "network_path_secrets.json secret entry is not an object".to_owned())?;
        entry.insert("socks_password".into(), Value::String(protected_password));
        entry.insert(
            "socks_username".into(),
            protected_username.map(Value::String).unwrap_or(Value::Null),
        );
        Ok(())
    })?;
    Ok(())
}

pub fn secret_is_configured(secrets_file: &Path, secret_ref: &str) -> Result<bool, String> {
    let raw = match fs::read_to_string(secrets_file) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(format!(
                "network_path_secrets.json could not be read: {error}"
            ))
        }
    };
    let value: Value = serde_json::from_str(&raw)
        .map_err(|_| "network_path_secrets.json is corrupt and was not reset".to_owned())?;
    let object = value
        .as_object()
        .ok_or_else(|| "network_path_secrets.json is corrupt and was not reset".to_owned())?;
    if let Some(version) = object.get("schema_version") {
        if version.as_u64() != Some(u64::from(SECRETS_SCHEMA_VERSION)) {
            return Err("network_path_secrets.json schema version is unsupported".into());
        }
    }
    let configured = object
        .get("secrets")
        .and_then(Value::as_object)
        .and_then(|secrets| secrets.get(secret_ref))
        .and_then(Value::as_object)
        .and_then(|entry| entry.get("socks_password"))
        .and_then(Value::as_str)
        .is_some_and(|value| {
            value
                .strip_prefix(DPAPI_PREFIX)
                .is_some_and(|rest| !rest.is_empty())
        });
    Ok(configured)
}
