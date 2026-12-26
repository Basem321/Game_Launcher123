//! Pure pacing/retry policy for keyless artwork fetches.
//!
//! Short exponential backoff (2 / 5 / 15 minutes, capped at 1 hour) for
//! transient failures (429, 5xx, network). `Retry-After` is honored (delta
//! seconds or HTTP date) and capped at one hour. A definitive 404 may use a
//! long cache; 429 and network errors NEVER do.

pub(crate) const MINUTE_MS: u64 = 60_000;
pub(crate) const BACKOFF_MINUTES: [u64; 3] = [2, 5, 15];
pub(crate) const MAX_BACKOFF_MS: u64 = 60 * MINUTE_MS;
pub(crate) const NOT_FOUND_TTL_MS: u64 = 24 * 60 * MINUTE_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryKind {
    NotFound,
    RateLimited,
    Network,
    ServerError,
    InvalidImage,
}

impl RetryKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            RetryKind::NotFound => "not_found",
            RetryKind::RateLimited => "rate_limited",
            RetryKind::Network => "network",
            RetryKind::ServerError => "server_error",
            RetryKind::InvalidImage => "invalid_image",
        }
    }

    /// Only a definitive 404 may be remembered for 24h. 429 and network
    /// errors must retry after the short backoff instead.
    pub(crate) fn long_cache_allowed(self) -> bool {
        matches!(self, RetryKind::NotFound)
    }

    /// Transient failures (429, 5xx, timeout/network) stay retryable until
    /// a real portrait or final non-transient outcome lands.
    pub(crate) fn is_transient(self) -> bool {
        matches!(
            self,
            RetryKind::RateLimited | RetryKind::ServerError | RetryKind::Network
        )
    }

    pub(crate) fn from_status(status: u16) -> RetryKind {
        match status {
            404 | 410 => RetryKind::NotFound,
            429 => RetryKind::RateLimited,
            500..=599 => RetryKind::ServerError,
            _ => RetryKind::Network,
        }
    }
}

/// Delay before the next attempt: attempt 1 -> 2m, 2 -> 5m, 3 -> 15m,
/// 4+ -> 60m (capped). `attempt` is 1-based.
pub(crate) fn backoff_ms(attempt: u32) -> u64 {
    let index = attempt.saturating_sub(1) as usize;
    match BACKOFF_MINUTES.get(index) {
        Some(minutes) => minutes * MINUTE_MS,
        None => MAX_BACKOFF_MS,
    }
}

/// Parse a `Retry-After` header value (delta seconds or IMF-fixdate) into
/// milliseconds from `now_unix_s`, capped at one hour. Past dates -> 0.
pub(crate) fn parse_retry_after_ms(value: &str, now_unix_s: u64) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let seconds: u64 = trimmed.parse().ok()?;
        return Some(seconds.saturating_mul(1000).min(MAX_BACKOFF_MS));
    }
    let target = parse_http_date_unix(trimmed)?;
    Some(
        target
            .saturating_sub(now_unix_s)
            .saturating_mul(1000)
            .min(MAX_BACKOFF_MS),
    )
}

fn parse_http_date_unix(value: &str) -> Option<u64> {
    // IMF-fixdate: "Sun, 06 Nov 1994 08:49:37 GMT"
    let parts: Vec<&str> = value.split_whitespace().collect();
    if parts.len() != 6 || !parts[5].eq_ignore_ascii_case("GMT") {
        return None;
    }
    let day: i64 = parts[1].parse().ok()?;
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| parts[2].eq_ignore_ascii_case(m))? as i64
        + 1;
    let year: i64 = parts[3].parse().ok()?;
    let time: Vec<&str> = parts[4].split(':').collect();
    if time.len() != 3 {
        return None;
    }
    let (hour, minute, second): (i64, i64, i64) = (
        time[0].parse().ok()?,
        time[1].parse().ok()?,
        time[2].parse().ok()?,
    );
    if !(1..=31).contains(&day) || !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    if !(0..=60).contains(&second) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let total = days * 86_400 + hour * 3_600 + minute * 60 + second;
    u64::try_from(total).ok()
}

/// Howard Hinnant's days-from-civil algorithm (days since 1970-01-01).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Computes `next_retry_at_ms` for a failed attempt.
pub(crate) fn next_retry_at_ms(
    now_ms: u64,
    attempt: u32,
    kind: RetryKind,
    retry_after_header: Option<&str>,
) -> u64 {
    let delay = if kind.long_cache_allowed() {
        NOT_FOUND_TTL_MS
    } else {
        let backoff = backoff_ms(attempt);
        retry_after_header
            .and_then(|header| parse_retry_after_ms(header, now_ms / 1000))
            .map(|ms| ms.max(1000))
            .map(|ms| ms.min(MAX_BACKOFF_MS))
            .unwrap_or(backoff)
    };
    now_ms.saturating_add(delay)
}

/// Whether a stored retry record still blocks a new attempt at `now_ms`.
pub(crate) fn is_backing_off(next_retry_at_ms: u64, now_ms: u64) -> bool {
    next_retry_at_ms > now_ms
}

/// Simple spacing limiter: at least `min_interval_ms` between starts.
/// `reserve` returns how long the caller must wait before its slot (0 = go).
#[derive(Debug, Clone)]
pub(crate) struct RateLimiter {
    min_interval_ms: u64,
    next_allowed_ms: u64,
}

impl RateLimiter {
    pub(crate) fn new(min_interval_ms: u64) -> Self {
        Self {
            min_interval_ms,
            next_allowed_ms: 0,
        }
    }

    pub(crate) fn reserve(&mut self, now_ms: u64) -> u64 {
        let start = now_ms.max(self.next_allowed_ms);
        self.next_allowed_ms = start.saturating_add(self.min_interval_ms);
        start - now_ms
    }
}

#[cfg(test)]
#[path = "artwork_queue_tests.rs"]
mod tests;
