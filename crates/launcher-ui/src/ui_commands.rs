use radial_core::wheel::SpinPlanner;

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
pub fn spin_wheel(slice_count: usize, target_slice: usize) -> serde_json::Value {
    let plan = SpinPlanner::plan_spin(
        slice_count,
        target_slice,
        SpinPlanner::DEFAULT_DURATION_SECONDS,
    );
    serde_json::json!({
        "targetSlice": plan.target_slice,
        "totalDurationSeconds": plan.total_duration_seconds
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spin_wheel_returns_a_complete_plan() {
        let plan = SpinPlanner::plan_spin(8, 3, SpinPlanner::DEFAULT_DURATION_SECONDS);
        assert_eq!(plan.target_slice, 3);
        assert!(!plan.steps.is_empty());
    }
}
