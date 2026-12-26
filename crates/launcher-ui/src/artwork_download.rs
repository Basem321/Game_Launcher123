//! Validated remote artwork downloads: HTTPS-only, host
//! allowlist, manual redirect re-validation, size/magic caps.
//!
//! EVERY remote artwork image (resolver candidates, Steam capsule,
//! Steam header, SteamGridDB grids) must pass through
//! `safe_download_image_classified`. API metadata calls (SGDB search/grids)
//! keep their bearer header, but image URLs never carry credentials
//! and are fetched without an Authorization header.
//!
//! DNS-rebinding residual risk (documented honestly): URLs and
//! redirect hops are validated before connecting, and literal
//! loopback/private/link-local destinations are refused, but the
//! hostname is resolved by the HTTP stack after validation. A
//! hostile DNS answer (or a rebinding TTL change) could therefore
//! point an allowlisted name at a private address; we do not pin the
//! resolved address. TLS certificate + hostname verification still
//! applies, so this requires a compromised/malicious allowlisted
//! provider, and the response is still size/magic/content-type
//! checked. Pinning would need a custom resolver and is intentionally
//! out of scope to avoid breaking corporate proxies.
//!
//! No API key, token, cookie, or Authorization header is ever
//! attached to an image request.

use crate::artwork_queue::RetryKind;
use std::io::Read;

const ALLOWED_REMOTE_SUFFIXES: &[&str] = &[
    "steamstatic.com",
    "akamaized.net",
    "igdb.com",
    "steamgriddb.com",
    "wikimedia.org",
    "wikipedia.org",
];

const MAX_REDIRECT_HOPS: usize = 3;

#[cfg(test)]
pub(crate) fn is_remote_candidate(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Validate a remote artwork URL for download: HTTPS only, no
/// embedded credentials, host not localhost/private/link-local
/// (literal IPs), and host allowlisted. Pure — unit-tested without
/// network.
pub(crate) fn validate_remote_image_url(raw: &str) -> Option<url::Url> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host == "localhost" || host.ends_with(".localhost") {
        return None;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_multicast()
                    || v4.is_broadcast()
                    || v4.is_unspecified()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unique_local()
                    || v6.is_unicast_link_local()
                    || v6.is_multicast()
                    || v6.is_unspecified()
            }
        };
        if blocked {
            return None;
        }
    }
    let allowed = ALLOWED_REMOTE_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")));
    allowed.then_some(parsed)
}

/// One HTTP response as seen by the redirect validator. Only an
/// injected transport can construct this in tests; production uses
/// `fetch_ureq_with_headers` below.
pub(crate) struct RemoteResponse {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

pub(crate) type ClassifiedResponse = (RemoteResponse, Option<String>);
pub(crate) type ClassifiedFetch<'a> = dyn Fn(&str, u64) -> Option<ClassifiedResponse> + 'a;

fn fetch_ureq_with_headers(url: &str, max_bytes: u64) -> Option<ClassifiedResponse> {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout_read(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .redirects(0)
            .build()
    });
    let response = match agent
        .get(url)
        // No credentials: image requests are anonymous.
        .set("User-Agent", "RadialLauncher")
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::Status(_, response)) => response,
        Err(_) => return None,
    };
    let status = response.status();
    let location = response.header("Location").map(str::to_owned);
    let content_type = response.header("Content-Type").map(str::to_owned);
    let retry_after = response.header("Retry-After").map(str::to_owned);
    let mut body = Vec::new();
    if status == 200 {
        response
            .into_reader()
            .take(max_bytes + 1)
            .read_to_end(&mut body)
            .ok()?;
    }
    Some((
        RemoteResponse {
            status,
            location,
            content_type,
            body,
        },
        retry_after,
    ))
}

fn rejected_content_type(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let lower = value.to_ascii_lowercase();
    lower.starts_with("text/") || lower.contains("json") || lower.contains("html")
}

/// Redirect-validating download core. `fetch` is injectable so every
/// rule below is proven deterministically without network access.
#[cfg(test)]
pub(crate) fn download_validated_image(
    raw_url: &str,
    max_bytes: u64,
    fetch: &dyn Fn(&str, u64) -> Option<RemoteResponse>,
) -> Option<Vec<u8>> {
    let mut current = validate_remote_image_url(raw_url)?;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let response = fetch(current.as_str(), max_bytes)?;
        match response.status {
            200 => {
                if response.body.len() as u64 > max_bytes
                    || rejected_content_type(response.content_type.as_deref())
                {
                    return None;
                }
                super::super::image_extension(&response.body)?;
                return Some(response.body);
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = response.location?;
                let next = current.join(&location).ok()?;
                // Every hop is re-validated: a public allowlisted URL
                // cannot redirect to HTTP, a literal private IP, or
                // another host outside the allowlist.
                current = validate_remote_image_url(next.as_str())?;
            }
            _ => return None,
        }
    }
    None
}

/// Status-aware failure for the hero/backdrop and card ladders: distinguishes
/// 404, 429 (with `Retry-After`), 5xx, network/timeout and invalid-image
/// outcomes so retry policy never long-caches transient errors and logs show
/// exact rejection reasons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteFailure {
    pub kind: RetryKind,
    pub retry_after: Option<String>,
    pub status: Option<u16>,
    pub detail: String,
}

fn failure(kind: RetryKind, status: Option<u16>, detail: impl Into<String>) -> RemoteFailure {
    RemoteFailure {
        kind,
        retry_after: None,
        status,
        detail: detail.into(),
    }
}

pub(crate) fn download_validated_image_classified(
    raw_url: &str,
    max_bytes: u64,
    fetch: &ClassifiedFetch,
) -> Result<Vec<u8>, RemoteFailure> {
    let mut current = validate_remote_image_url(raw_url)
        .ok_or_else(|| failure(RetryKind::Network, None, "url rejected by allowlist"))?;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let Some((response, retry_after)) = fetch(current.as_str(), max_bytes) else {
            return Err(failure(
                RetryKind::Network,
                None,
                "timeout or network error",
            ));
        };
        match response.status {
            200 => {
                if response.body.len() as u64 > max_bytes {
                    return Err(failure(
                        RetryKind::InvalidImage,
                        Some(200),
                        format!("size {} exceeds limit {}", response.body.len(), max_bytes),
                    ));
                }
                if rejected_content_type(response.content_type.as_deref()) {
                    return Err(failure(
                        RetryKind::InvalidImage,
                        Some(200),
                        format!(
                            "rejected content-type {}",
                            response.content_type.as_deref().unwrap_or("")
                        ),
                    ));
                }
                if super::super::image_extension(&response.body).is_none() {
                    return Err(failure(
                        RetryKind::InvalidImage,
                        Some(200),
                        format!("bad magic or tiny payload ({} bytes)", response.body.len()),
                    ));
                }
                return Ok(response.body);
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = response.location.ok_or_else(|| {
                    failure(
                        RetryKind::Network,
                        Some(response.status),
                        "redirect missing location",
                    )
                })?;
                let next = current.join(&location).map_err(|_| {
                    failure(
                        RetryKind::Network,
                        Some(response.status),
                        "invalid redirect url",
                    )
                })?;
                current = validate_remote_image_url(next.as_str()).ok_or_else(|| {
                    failure(
                        RetryKind::Network,
                        Some(response.status),
                        "redirect blocked",
                    )
                })?;
            }
            status => {
                return Err(RemoteFailure {
                    kind: RetryKind::from_status(status),
                    retry_after,
                    status: Some(status),
                    detail: format!("http {status}"),
                })
            }
        }
    }
    Err(failure(RetryKind::Network, None, "too many redirects"))
}

pub(crate) fn safe_download_image_classified(raw_url: &str) -> Result<Vec<u8>, RemoteFailure> {
    download_validated_image_classified(
        raw_url,
        super::super::MAX_IMAGE_BYTES,
        &fetch_ureq_with_headers,
    )
}

#[cfg(test)]
#[path = "artwork_download_tests.rs"]
mod tests;
