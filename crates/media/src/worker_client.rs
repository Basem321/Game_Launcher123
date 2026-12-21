//! Worker HTTP client with short timeouts, jittered exponential backoff,
//! `Retry-After` support and a process-wide circuit breaker.
//!
//! Fail-open contract: every Worker problem (disabled, offline, 429, 5xx,
//! bad JSON, timeout, open circuit) becomes a typed `WorkerError` that the
//! resolver logs and skips; keyless sources continue.

use crate::failure_cache::MediaFailureKind;
use crate::models::HttpTransport;
use crate::time::Clock;
use std::sync::{Arc, Mutex, OnceLock};

pub const CIRCUIT_FAILURE_THRESHOLD: u32 = 3;
pub const CIRCUIT_OPEN_MS: i64 = 10 * 60_000;
const MAX_ATTEMPTS: u32 = 3;
const BASE_BACKOFF_MS: i64 = 250;
const MAX_RETRY_AFTER_WAIT_MS: u64 = 5_000;
const WORKER_TIMEOUT_MS: u64 = 8_000;
const MAX_WORKER_BODY_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerErrorKind {
    Disabled,
    CircuitOpen,
    NotFound,
    RateLimited,
    Network,
    Server,
    Protocol,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerError {
    pub kind: WorkerErrorKind,
    pub retry_after_secs: Option<u64>,
    pub reason: String,
}

impl WorkerError {
    fn new(kind: WorkerErrorKind, retry_after_secs: Option<u64>, reason: &str) -> Self {
        Self {
            kind,
            retry_after_secs,
            reason: reason.to_owned(),
        }
    }

    pub fn is_skip(&self) -> bool {
        matches!(
            self.kind,
            WorkerErrorKind::CircuitOpen | WorkerErrorKind::Disabled
        )
    }

    pub fn failure_kind(&self) -> MediaFailureKind {
        match self.kind {
            WorkerErrorKind::NotFound => MediaFailureKind::NotFound,
            WorkerErrorKind::RateLimited => MediaFailureKind::RateLimited,
            _ => MediaFailureKind::Network,
        }
    }
}

#[derive(Debug, Default)]
struct CircuitInner {
    consecutive_failures: u32,
    open_until_ms: i64,
}

/// Process-wide circuit breaker: after `CIRCUIT_FAILURE_THRESHOLD` consecutive
/// Worker request failures, the online source is skipped for 10 minutes.
#[derive(Debug, Clone, Default)]
pub struct CircuitBreaker {
    inner: Arc<Mutex<CircuitInner>>,
}

impl CircuitBreaker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn global() -> Self {
        static GLOBAL: OnceLock<CircuitBreaker> = OnceLock::new();
        GLOBAL.get_or_init(CircuitBreaker::new).clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CircuitInner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Whether a Worker request may be attempted at `now_ms`.
    pub fn allow(&self, now_ms: i64) -> bool {
        let mut inner = self.lock();
        if inner.open_until_ms == 0 {
            return true;
        }
        if now_ms < inner.open_until_ms {
            return false;
        }
        // Half-open: allow a probe, but one more failure re-opens immediately.
        inner.open_until_ms = 0;
        inner.consecutive_failures = CIRCUIT_FAILURE_THRESHOLD.saturating_sub(1);
        true
    }

    pub fn record_success(&self) {
        let mut inner = self.lock();
        inner.consecutive_failures = 0;
        inner.open_until_ms = 0;
    }

    pub fn record_failure(&self, now_ms: i64) {
        let mut inner = self.lock();
        inner.consecutive_failures = inner.consecutive_failures.saturating_add(1);
        if inner.consecutive_failures >= CIRCUIT_FAILURE_THRESHOLD {
            inner.open_until_ms = now_ms.saturating_add(CIRCUIT_OPEN_MS);
            inner.consecutive_failures = 0;
        }
    }

    pub fn is_open(&self, now_ms: i64) -> bool {
        let inner = self.lock();
        inner.open_until_ms != 0 && now_ms < inner.open_until_ms
    }

    pub fn retry_in_ms(&self, now_ms: i64) -> i64 {
        let inner = self.lock();
        if inner.open_until_ms == 0 {
            0
        } else {
            (inner.open_until_ms - now_ms).max(0)
        }
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.lock().consecutive_failures
    }
}

/// HTTP client for the deployed media Worker.
pub struct WorkerClient<'a> {
    pub base_url: &'a str,
    pub install_id: &'a str,
    pub transport: &'a dyn HttpTransport,
    pub clock: &'a dyn Clock,
    pub sleep_fn: &'a dyn Fn(i64),
    pub circuit: &'a CircuitBreaker,
}

impl<'a> WorkerClient<'a> {
    pub fn new(
        base_url: &'a str,
        install_id: &'a str,
        transport: &'a dyn HttpTransport,
        clock: &'a dyn Clock,
        sleep_fn: &'a dyn Fn(i64),
        circuit: &'a CircuitBreaker,
    ) -> Self {
        Self {
            base_url,
            install_id,
            transport,
            clock,
            sleep_fn,
            circuit,
        }
    }

    /// Jittered exponential backoff: 250-500 ms, then 500-750 ms.
    fn backoff_ms(&self, attempt: u32) -> i64 {
        let base = BASE_BACKOFF_MS.saturating_mul(1i64 << attempt.min(4));
        let seed = (self.clock.now_unix_ms() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (u64::from(attempt) << 32)
            ^ (self.install_id.len() as u64);
        base + (seed % 251) as i64
    }

    fn headers(&self) -> [(&'a str, &'a str); 3] {
        [
            ("Accept", "application/json"),
            ("X-Radial-Install-Id", self.install_id),
            ("User-Agent", "RadialLauncher/2.0"),
        ]
    }

    /// GET a Worker endpoint. `Ok(None)` is a definitive 404 (not found);
    /// `Err` is any fail-open condition the caller should log and skip.
    pub fn get_json(&self, path: &str) -> Result<Option<serde_json::Value>, WorkerError> {
        let now = self.clock.now_unix_ms();
        if !self.circuit.allow(now) {
            return Err(WorkerError::new(
                WorkerErrorKind::CircuitOpen,
                Some(((self.circuit.retry_in_ms(now) / 1000).max(1)) as u64),
                "media service circuit open",
            ));
        }
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), path);
        let headers = self.headers();
        let mut attempt = 0u32;
        loop {
            match self
                .transport
                .get_with_timeout(&url, &headers, WORKER_TIMEOUT_MS)
            {
                Ok(response) => {
                    if response.status == 200 {
                        if response.body.len() > MAX_WORKER_BODY_BYTES {
                            self.circuit.record_failure(self.clock.now_unix_ms());
                            return Err(WorkerError::new(
                                WorkerErrorKind::Protocol,
                                None,
                                "media service response too large",
                            ));
                        }
                        let parsed = serde_json::from_str::<serde_json::Value>(&response.body);
                        match parsed {
                            Ok(value)
                                if value.get("schema").and_then(|v| v.as_u64()) == Some(1) =>
                            {
                                self.circuit.record_success();
                                return Ok(Some(value));
                            }
                            _ => {
                                self.circuit.record_failure(self.clock.now_unix_ms());
                                return Err(WorkerError::new(
                                    WorkerErrorKind::Protocol,
                                    None,
                                    "media service returned invalid JSON",
                                ));
                            }
                        }
                    }
                    if response.status == 404 {
                        self.circuit.record_success();
                        return Ok(None);
                    }
                    if response.status == 429 || response.status >= 500 {
                        let kind = if response.status == 429 {
                            WorkerErrorKind::RateLimited
                        } else {
                            WorkerErrorKind::Server
                        };
                        let retry_after = response.retry_after_secs;
                        let wait_ok = retry_after.is_none_or(|secs| {
                            secs.saturating_mul(1000) <= MAX_RETRY_AFTER_WAIT_MS
                        });
                        if attempt + 1 < MAX_ATTEMPTS && wait_ok {
                            let retry_wait = retry_after
                                .map(|secs| (secs as i64).saturating_mul(1000))
                                .unwrap_or(0);
                            (self.sleep_fn)(retry_wait.max(self.backoff_ms(attempt)));
                            attempt += 1;
                            continue;
                        }
                        self.circuit.record_failure(self.clock.now_unix_ms());
                        return Err(WorkerError::new(
                            kind,
                            retry_after,
                            &format!("media service HTTP {}", response.status),
                        ));
                    }
                    // Other 4xx: our request was rejected; server is healthy,
                    // so do not trip the breaker. Fail open.
                    return Err(WorkerError::new(
                        WorkerErrorKind::Protocol,
                        None,
                        &format!("media service HTTP {}", response.status),
                    ));
                }
                Err(_) => {
                    if attempt + 1 < MAX_ATTEMPTS {
                        (self.sleep_fn)(self.backoff_ms(attempt));
                        attempt += 1;
                        continue;
                    }
                    self.circuit.record_failure(self.clock.now_unix_ms());
                    return Err(WorkerError::new(
                        WorkerErrorKind::Network,
                        None,
                        "media service network error",
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "worker_client_tests.rs"]
mod tests;
