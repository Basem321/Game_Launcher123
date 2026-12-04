use crate::agent_bridge::send_to_agent;
use radial_ipc::{Request, Response};

#[tauri::command]
pub fn guard_status() -> Result<Response, String> {
    send_to_agent(Request::Status)
}

#[tauri::command]
pub fn guard_dry_run(profile: String) -> Result<Response, String> {
    send_to_agent(Request::DryRun { profile })
}

#[tauri::command]
pub fn guard_metrics() -> Result<Response, String> {
    send_to_agent(Request::GetMetrics)
}
