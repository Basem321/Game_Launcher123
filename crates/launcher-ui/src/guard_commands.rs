use crate::agent_bridge::send_to_agent;
use crate::launcher_settings::data_dir;
use radial_ipc::{Request, Response};
use std::fs;
use std::path::Path;

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("guard task failed: {err}"))?
}

#[tauri::command]
pub async fn guard_status() -> Result<Response, String> {
    run_blocking(|| send_to_agent(Request::Status)).await
}

#[tauri::command]
pub async fn guard_dry_run(profile: String) -> Result<Response, String> {
    run_blocking(move || send_to_agent(Request::DryRun { profile })).await
}

#[tauri::command]
pub async fn guard_metrics() -> Result<Response, String> {
    run_blocking(|| send_to_agent(Request::GetMetrics)).await
}

#[tauri::command]
pub async fn guard_stop() -> Result<Response, String> {
    run_blocking(|| send_to_agent(Request::Off)).await
}

#[tauri::command]
pub async fn guard_start(exe_hint: String, profile: String) -> Result<Response, String> {
    run_blocking(move || send_to_agent(Request::GameStarted { exe_hint, profile })).await
}

/// Restores one adaptive action immediately; the service validates the id.
#[tauri::command]
pub async fn guard_restore_offender(id: String) -> Result<Response, String> {
    ensure_guard_controls(guard_controls_enabled())?;
    run_blocking(move || send_to_agent(Request::RestoreOffender { id })).await
}

/// Permanently exempts one executable from adaptive actions.
#[tauri::command]
pub async fn guard_protect_app(exe: String) -> Result<Response, String> {
    ensure_guard_controls(guard_controls_enabled())?;
    run_blocking(move || send_to_agent(Request::ProtectApp { exe })).await
}

fn guard_controls_enabled() -> bool {
    crate::features::FeaturesConfig::load_from(&crate::features::FeaturesConfig::default_path())
        .guard_controls
}

fn ensure_guard_controls(enabled: bool) -> Result<(), String> {
    if enabled {
        Ok(())
    } else {
        Err("guard_controls is disabled in features.json".into())
    }
}

#[tauri::command]
pub async fn get_guard_profile() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(load_guard_profile_sync)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn set_guard_profile(profile: String) -> Result<String, String> {
    run_blocking(move || save_guard_profile_to(&data_dir().join("guard.json"), &profile)).await
}

pub(crate) fn load_guard_profile_sync() -> String {
    load_guard_profile_from(&data_dir().join("guard.json"))
}

pub(crate) fn load_guard_profile_from(path: &Path) -> String {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|val| {
            val.get("profile")
                .and_then(|p| p.as_str())
                .map(str::to_owned)
        })
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| "balanced".to_owned())
}

fn save_guard_profile_to(path: &Path, profile: &str) -> Result<String, String> {
    let trimmed = profile.trim().to_ascii_lowercase();
    if !matches!(trimmed.as_str(), "balanced" | "aggressive") {
        return Err("profile must be 'balanced' or 'aggressive'".to_owned());
    }
    let mut root = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = root.as_object_mut() {
        obj.insert("profile".into(), serde_json::Value::String(trimmed.clone()));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())?;
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::{ensure_guard_controls, load_guard_profile_from, save_guard_profile_to};
    use std::path::PathBuf;

    #[test]
    fn adaptive_controls_require_the_feature_flag() {
        assert!(ensure_guard_controls(false).is_err());
        assert!(ensure_guard_controls(true).is_ok());
    }

    #[test]
    fn guard_profile_save_preserves_unknown_fields() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/guard-profile");
        let path = dir.join("guard.json");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(
            &path,
            r#"{"profile":"balanced","manual_exes":["custom.exe"]}"#,
        )
        .unwrap();

        let saved = save_guard_profile_to(&path, "aggressive").unwrap();
        assert_eq!(saved, "aggressive");
        assert_eq!(load_guard_profile_from(&path), "aggressive");
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("manual_exes"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
