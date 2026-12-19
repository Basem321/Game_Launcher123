//! Route preview/apply/restore commands over the persistent host-route owner.

use super::*;
use crate::network_path_routes::now_ms;
use radial_network_path::routes::{RouteApplyReport, RoutePreview, RouteRestoreReport, RouteSpec};

#[tauri::command]
pub async fn network_path_route_preview(spec: RouteSpec) -> Result<RoutePreview, String> {
    run_blocking(move || with_route_service(|service| service.preview(spec, now_ms()))).await
}

#[tauri::command]
pub async fn network_path_route_apply(
    confirmation_token: String,
) -> Result<RouteApplyReport, String> {
    ensure_network_path_engine(feature_enabled())?;
    run_blocking(move || with_route_service(|service| service.apply(&confirmation_token, now_ms())))
        .await
}

#[tauri::command]
pub async fn network_path_route_restore() -> Result<RouteRestoreReport, String> {
    // Rollback safety, like Guard Stop: never gated on the feature flag.
    run_blocking(|| with_route_service(|service| service.restore(now_ms()))).await
}
