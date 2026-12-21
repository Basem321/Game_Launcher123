use super::*;

#[test]
fn backoff_sequence_is_2_5_15_then_capped_at_one_hour() {
    assert_eq!(backoff_ms(1), 2 * MINUTE_MS);
    assert_eq!(backoff_ms(2), 5 * MINUTE_MS);
    assert_eq!(backoff_ms(3), 15 * MINUTE_MS);
    assert_eq!(backoff_ms(4), MAX_BACKOFF_MS);
    assert_eq!(backoff_ms(99), MAX_BACKOFF_MS);
}

#[test]
fn retry_after_seconds_and_http_date_are_honored_and_capped() {
    assert_eq!(parse_retry_after_ms("30", 1_000), Some(30_000));
    assert_eq!(parse_retry_after_ms("999999", 1_000), Some(MAX_BACKOFF_MS));
    // Sun, 06 Nov 1994 08:49:37 GMT == 784111777
    assert_eq!(
        parse_retry_after_ms("Sun, 06 Nov 1994 08:49:37 GMT", 784111777),
        Some(0)
    );
    assert_eq!(
        parse_retry_after_ms("Sun, 06 Nov 1994 08:50:37 GMT", 784111777),
        Some(60_000)
    );
    assert_eq!(parse_retry_after_ms("garbage", 1_000), None);
    assert_eq!(parse_retry_after_ms("", 1_000), None);
}

#[test]
fn rate_limit_and_network_errors_never_use_the_24h_cache() {
    assert!(!RetryKind::RateLimited.long_cache_allowed());
    assert!(!RetryKind::Network.long_cache_allowed());
    assert!(!RetryKind::ServerError.long_cache_allowed());
    assert!(!RetryKind::InvalidImage.long_cache_allowed());
    assert!(RetryKind::NotFound.long_cache_allowed());

    let now = 10_000_000;
    let limited = next_retry_at_ms(now, 1, RetryKind::RateLimited, None);
    assert_eq!(limited - now, 2 * MINUTE_MS);
    let with_header = next_retry_at_ms(now, 1, RetryKind::RateLimited, Some("120"));
    assert_eq!(with_header - now, 120_000);
    let capped = next_retry_at_ms(now, 1, RetryKind::RateLimited, Some("7200"));
    assert_eq!(capped - now, MAX_BACKOFF_MS);
    let network = next_retry_at_ms(now, 2, RetryKind::Network, None);
    assert_eq!(network - now, 5 * MINUTE_MS);
    let not_found = next_retry_at_ms(now, 1, RetryKind::NotFound, None);
    assert_eq!(not_found - now, NOT_FOUND_TTL_MS);
    assert!(is_backing_off(network, now + 1000));
    assert!(!is_backing_off(network, now + 5 * MINUTE_MS));
}

#[test]
fn status_classification_matches_policy() {
    assert_eq!(RetryKind::from_status(404), RetryKind::NotFound);
    assert_eq!(RetryKind::from_status(410), RetryKind::NotFound);
    assert_eq!(RetryKind::from_status(429), RetryKind::RateLimited);
    assert_eq!(RetryKind::from_status(503), RetryKind::ServerError);
    assert_eq!(RetryKind::from_status(0), RetryKind::Network);
}

#[test]
fn rate_limiter_spaces_requests() {
    let mut limiter = RateLimiter::new(250);
    assert_eq!(limiter.reserve(1_000), 0);
    assert_eq!(limiter.reserve(1_100), 150);
    assert_eq!(limiter.reserve(1_300), 200);
    assert_eq!(limiter.reserve(1_750), 0);
    assert_eq!(limiter.reserve(1_750), 250);
}
