use crate::agent_bridge::send_to_agent;
use radial_ipc::{Request, Response};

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
