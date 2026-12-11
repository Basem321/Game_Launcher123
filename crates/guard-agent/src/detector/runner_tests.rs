use super::{evaluation_due, ActivateBackoff, MIN_EVALUATION_INTERVAL};
use std::time::{Duration, Instant};

#[test]
fn process_event_bursts_are_coalesced_for_at_least_half_a_second() {
    let last = Instant::now();
    assert!(!evaluation_due(
        last + Duration::from_millis(499),
        Some(last)
    ));
    assert!(evaluation_due(last + MIN_EVALUATION_INTERVAL, Some(last)));
    assert!(evaluation_due(last, None));
}

#[test]
fn failed_activation_backs_off_exponentially_and_resets() {
    let mut backoff = ActivateBackoff::default();
    let t0 = Instant::now();
    assert!(!backoff.is_cooling_down(t0));
    backoff.record_failure(t0);
    assert!(backoff.is_cooling_down(t0 + Duration::from_secs(7)));
    assert!(!backoff.is_cooling_down(t0 + Duration::from_secs(8)));

    backoff.record_failure(t0 + Duration::from_secs(8));
    assert!(backoff.is_cooling_down(t0 + Duration::from_secs(23)));
    assert!(!backoff.is_cooling_down(t0 + Duration::from_secs(24)));

    backoff.reset();
    assert!(!backoff.is_cooling_down(t0));
}
