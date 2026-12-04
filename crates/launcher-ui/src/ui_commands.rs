use crate::mascot_stage::plan_immediate_spin;

#[tauri::command]
pub fn window_control(window: tauri::WebviewWindow, action: String) {
    match action.as_str() {
        "minimize" => {
            let _ = window.minimize();
        }
        "close" => {
            let _ = window.close();
        }
        _ => {}
    }
}

#[tauri::command]
pub fn spin_wheel(
    slice_count: usize,
    target_slice: usize,
    mascot_ready: bool,
) -> serde_json::Value {
    let (plan, used_null) = plan_immediate_spin(slice_count, target_slice, mascot_ready);
    serde_json::json!({
        "targetSlice": plan.target_slice,
        "totalDurationSeconds": plan.total_duration_seconds,
        "usedNullMascotStage": used_null
    })
}
