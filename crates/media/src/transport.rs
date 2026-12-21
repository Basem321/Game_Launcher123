//! HTTP transport abstraction shared by the media providers.
//! Production uses `UreqTransport`; tests inject mock transports.

use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    /// Parsed `Retry-After` seconds when the server sent one (BUG-061).
    pub retry_after_secs: Option<u64>,
}

pub trait HttpTransport: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String>;
    fn post(&self, url: &str, headers: &[(&str, &str)], body: &str)
        -> Result<HttpResponse, String>;

    /// GET with a short timeout for latency-sensitive calls (the online
    /// media service). Mock transports inherit this default and simply
    /// reuse `get`; `UreqTransport` uses a fast dedicated agent.
    fn get_with_timeout(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout_ms: u64,
    ) -> Result<HttpResponse, String> {
        let _ = timeout_ms;
        self.get(url, headers)
    }
}

#[derive(Debug, Default)]
pub struct UreqTransport;

/// Shared agent with explicit bounded timeouts (BUG-059). Previously
/// `ureq::get/post` built a fresh Agent per call (new TLS handshake
/// per candidate) with ureq's defaults: 30s connect but NO read,
/// write, or overall timeout — a slow-drip endpoint hung resolve()
/// forever. TLS verification stays on (rustls/webpki defaults).
fn shared_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(10))
            .timeout_write(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
    })
}

/// Fast agent for the online media service: short timeouts so a slow or
/// unreachable Worker fails open to keyless sources without blocking UI.
fn worker_agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .timeout_read(Duration::from_secs(6))
            .timeout_write(Duration::from_secs(6))
            .timeout(Duration::from_secs(8))
            .build()
    })
}

impl HttpTransport for UreqTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        let mut req = shared_agent().get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.call())
    }

    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<HttpResponse, String> {
        let mut req = shared_agent().post(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.send_string(body))
    }

    fn get_with_timeout(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout_ms: u64,
    ) -> Result<HttpResponse, String> {
        let agent = if timeout_ms <= 8_000 {
            worker_agent()
        } else {
            shared_agent()
        };
        let mut req = agent.get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.call())
    }
}

fn retry_after_secs(resp: &ureq::Response) -> Option<u64> {
    resp.header("Retry-After")
        .and_then(|v| v.trim().parse::<u64>().ok())
}

pub(crate) fn map_ureq(res: Result<ureq::Response, ureq::Error>) -> Result<HttpResponse, String> {
    // BUG-060: body read errors (oversize >10MiB, truncated reads)
    // surface as Err — previously swallowed as an empty body with the
    // original status, which sources then cached as NotFound.
    let read_body = |resp: ureq::Response| -> Result<HttpResponse, String> {
        let status = resp.status();
        let retry_after_secs = retry_after_secs(&resp);
        let body = resp
            .into_string()
            .map_err(|e| format!("network: reading response body failed: {e}"))?;
        Ok(HttpResponse {
            status,
            body,
            retry_after_secs,
        })
    };
    match res {
        Ok(resp) => read_body(resp),
        Err(ureq::Error::Status(_status, resp)) => read_body(resp),
        Err(e) => Err(format!("network: {e}")),
    }
}
