use radial_core::wheel::{SpinPlan, SpinPlanner};

/// Executes a wheel spin immediately via `NullMascotStage` semantics when mascot is disabled or unready.
pub fn plan_immediate_spin(
    slice_count: usize,
    target_slice: usize,
    mascot_ready: bool,
) -> (SpinPlan, bool) {
    let plan = SpinPlanner::plan_spin(
        slice_count,
        target_slice,
        SpinPlanner::DEFAULT_DURATION_SECONDS,
    );
    let used_null_stage = !mascot_ready;
    (plan, used_null_stage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spin_proceeds_immediately_with_null_mascot_stage() {
        let (plan, used_null) = plan_immediate_spin(8, 3, false);
        assert!(used_null);
        assert_eq!(plan.target_slice, 3);
        assert!(!plan.steps.is_empty());
    }
}
