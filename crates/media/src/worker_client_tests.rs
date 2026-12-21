use super::*;
use crate::models::HttpResponse;
use crate::time::FakeClock;
use std::collections::VecDeque;
use std::sync::Mutex;

type RecordedCall = (String, Vec<(String, String)>);

#[derive(Default)]
struct MockHttp {
    replies: Mutex<VecDeque<Result<HttpResponse, String>>>,
    calls: Mutex<Vec<RecordedCall>>,
}

impl MockHttp {
    fn push(&self, status: u16, body: &str, retry_after_secs: Option<u64>) {
        self.replies.lock().unwrap().push_back(Ok(HttpResponse {
            status,
            body: body.to_owned(),
            retry_after_secs,
        }));
    }

    fn push_err(&self, message: &str) {
        self.replies
            .lock()
            .unwrap()
            .push_back(Err(message.to_owned()));
    }

    fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl HttpTransport for MockHttp {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.calls.lock().unwrap().push((
            url.to_owned(),
            headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        ));
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("no mock reply".to_owned()))
    }

    fn post(
        &self,
        _url: &str,
        _headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        Err("unused".to_owned())
    }
}

#[test]
fn circuit_breaker_opens_after_threshold_for_ten_minutes_then_half_opens() {
    let breaker = CircuitBreaker::new();
    let t0 = 1_000_000;
    assert!(breaker.allow(t0));
    breaker.record_failure(t0);
    breaker.record_failure(t0);
    assert!(breaker.allow(t0));
    breaker.record_failure(t0);
    assert!(breaker.is_open(t0));
    assert!(!breaker.allow(t0 + 1_000));
    assert_eq!(breaker.retry_in_ms(t0), CIRCUIT_OPEN_MS);

    // After 10 minutes a single probe is allowed; one more failure re-opens.
    let later = t0 + CIRCUIT_OPEN_MS;
    assert!(breaker.allow(later));
    assert!(!breaker.is_open(later));
    breaker.record_failure(later);
    assert!(breaker.is_open(later));
    assert!(!breaker.allow(later + 1));

    // A success resets everything.
    let after = later + CIRCUIT_OPEN_MS;
    assert!(breaker.allow(after));
    breaker.record_success();
    assert!(!breaker.is_open(after));
    breaker.record_failure(after);
    breaker.record_failure(after);
    assert!(
        !breaker.is_open(after),
        "two failures below threshold stay closed"
    );
    breaker.record_success();
}

#[test]
fn client_retries_429_with_retry_after_then_succeeds_and_sends_install_header() {
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockHttp::default();
    transport.push(503, r#"{"error":"busy"}"#, Some(2));
    transport.push(200, r#"{"schema":1,"ok":true}"#, None);
    let sleeps = Mutex::new(Vec::new());
    let sleep_fn = |ms: i64| {
        sleeps.lock().unwrap().push(ms);
        clock.advance_ms(ms);
    };
    let breaker = CircuitBreaker::new();
    let client = WorkerClient::new(
        "https://media.example",
        "install-1234",
        &transport,
        &clock,
        &sleep_fn,
        &breaker,
    );
    let value = client.get_json("/v1/health").unwrap().unwrap();
    assert_eq!(value["ok"], true);
    assert!(sleeps.lock().unwrap()[0] >= 2000, "Retry-After: 2 honored");
    assert_eq!(transport.call_count(), 2);
    let calls = transport.calls.lock().unwrap();
    assert_eq!(calls[0].0, "https://media.example/v1/health");
    assert!(calls[0]
        .1
        .iter()
        .any(|(k, v)| k == "X-Radial-Install-Id" && v == "install-1234"));
    assert!(calls[0]
        .1
        .iter()
        .any(|(k, v)| k == "Accept" && v == "application/json"));
    assert!(!breaker.is_open(clock.now_unix_ms()));
}

#[test]
fn client_honors_long_retry_after_without_blocking_and_never_leaks_body() {
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockHttp::default();
    transport.push(429, r#"{"error":"rate_limited","secret":"nope"}"#, Some(60));
    let sleeps = Mutex::new(Vec::new());
    let sleep_fn = |ms: i64| sleeps.lock().unwrap().push(ms);
    let breaker = CircuitBreaker::new();
    let client = WorkerClient::new(
        "https://media.example",
        "install-1234",
        &transport,
        &clock,
        &sleep_fn,
        &breaker,
    );
    let err = client.get_json("/v1/match?title=Slow").unwrap_err();
    assert_eq!(err.kind, WorkerErrorKind::RateLimited);
    assert_eq!(err.retry_after_secs, Some(60));
    assert_eq!(
        err.failure_kind(),
        crate::failure_cache::MediaFailureKind::RateLimited
    );
    assert!(
        sleeps.lock().unwrap().is_empty(),
        "long Retry-After fails open immediately"
    );
    assert!(!err.reason.contains("secret"));
    assert_eq!(transport.call_count(), 1);
}

#[test]
fn client_uses_jittered_exponential_backoff_on_network_errors_then_records_circuit_failure() {
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockHttp::default();
    for _ in 0..3 {
        transport.push_err("network down");
    }
    let sleeps = Mutex::new(Vec::new());
    let sleep_fn = |ms: i64| {
        sleeps.lock().unwrap().push(ms);
        clock.advance_ms(ms);
    };
    let breaker = CircuitBreaker::new();
    let client = WorkerClient::new(
        "https://media.example",
        "install-1234",
        &transport,
        &clock,
        &sleep_fn,
        &breaker,
    );
    let err = client.get_json("/v1/game/1").unwrap_err();
    assert_eq!(err.kind, WorkerErrorKind::Network);
    assert_eq!(transport.call_count(), 3, "initial + 2 retries");
    let recorded = sleeps.lock().unwrap().clone();
    assert_eq!(recorded.len(), 2);
    assert!(
        (250..=500).contains(&recorded[0]),
        "first backoff jittered: {recorded:?}"
    );
    assert!(
        (500..=750).contains(&recorded[1]),
        "second backoff jittered: {recorded:?}"
    );
    assert_eq!(breaker.consecutive_failures(), 1);
}

#[test]
fn client_handles_404_bad_json_and_open_circuit_without_calling_transport() {
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockHttp::default();
    transport.push(404, r#"{"schema":1,"error":"not_found"}"#, None);
    transport.push(200, "{not json", None);
    transport.push(200, r#"{"schema":99}"#, None);
    let sleeps = Mutex::new(Vec::new());
    let sleep_fn = |ms: i64| sleeps.lock().unwrap().push(ms);
    let breaker = CircuitBreaker::new();
    let client = WorkerClient::new(
        "https://media.example",
        "install-1234",
        &transport,
        &clock,
        &sleep_fn,
        &breaker,
    );
    assert!(client.get_json("/v1/game/404").unwrap().is_none());
    assert_eq!(
        client.get_json("/v1/game/1").unwrap_err().kind,
        WorkerErrorKind::Protocol
    );
    assert_eq!(
        client.get_json("/v1/game/2").unwrap_err().kind,
        WorkerErrorKind::Protocol
    );

    let open = CircuitBreaker::new();
    for _ in 0..3 {
        open.record_failure(clock.now_unix_ms());
    }
    let calls_before = transport.call_count();
    let blocked = WorkerClient::new(
        "https://media.example",
        "install-1234",
        &transport,
        &clock,
        &sleep_fn,
        &open,
    );
    let err = blocked.get_json("/v1/health").unwrap_err();
    assert_eq!(err.kind, WorkerErrorKind::CircuitOpen);
    assert_eq!(
        transport.call_count(),
        calls_before,
        "open circuit skips transport"
    );
}
