//! Minimum sample/cooldown is path state; this adds switch-score hysteresis.

pub fn should_switch(current_score_ms: f64, candidate_score_ms: f64) -> bool {
    if !current_score_ms.is_finite() || !candidate_score_ms.is_finite() || candidate_score_ms < 0.0
    {
        return false;
    }
    let margin = (current_score_ms.abs() * 0.10).max(5.0);
    candidate_score_ms + margin < current_score_ms
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn near_identical_paths_do_not_flap() {
        assert!(!should_switch(100.0, 96.0));
        assert!(should_switch(100.0, 80.0));
        assert!(!should_switch(f64::NAN, 1.0));
    }
}
