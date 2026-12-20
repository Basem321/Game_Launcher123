//! Validated remote artwork downloads: HTTPS-only, host
//! allowlist, manual redirect re-validation, size/magic caps.
//!
//! EVERY remote artwork image (resolver candidates, Steam capsule,
//! Steam header, SteamGridDB grids, proxies) must pass through
//! `safe_download_image`. API metadata calls (SGDB search/grids)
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

pub(crate) fn is_remote_candidate(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Validate a remote artwork URL for download: HTTPS only, no
/// embedded credentials, host not localhost/private/link-local
/// (literal IPs), and host allowlisted (provider CDNs or the
/// configured proxy host). Pure — unit-tested without network.
pub(crate) fn validate_remote_image_url(raw: &str, proxy_host: Option<&str>) -> Option<url::Url> {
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
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
        || proxy_host.is_some_and(|proxy| host == proxy.to_ascii_lowercase());
    allowed.then_some(parsed)
}

fn configured_proxy_host() -> Option<String> {
    let settings =
        crate::launcher_settings::LauncherSettings::load(&crate::launcher_settings::data_dir());
    url::Url::parse(settings.media_proxy_url.trim())
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
}

/// One HTTP response as seen by the redirect validator. Only an
/// injected transport can construct this in tests; production uses
/// `fetch_ureq` below.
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

fn fetch_ureq(url: &str, max_bytes: u64) -> Option<RemoteResponse> {
    fetch_ureq_with_headers(url, max_bytes).map(|(response, _)| response)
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
pub(crate) fn download_validated_image(
    raw_url: &str,
    proxy_host: Option<&str>,
    max_bytes: u64,
    fetch: &dyn Fn(&str, u64) -> Option<RemoteResponse>,
) -> Option<Vec<u8>> {
    let mut current = validate_remote_image_url(raw_url, proxy_host)?;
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
                current = validate_remote_image_url(next.as_str(), proxy_host)?;
            }
            _ => return None,
        }
    }
    None
}

/// Download a validated remote image: manual redirect handling
/// (each hop re-validated), strict size cap, content-type and
/// magic-byte checks. No credentials are ever attached.
pub(crate) fn safe_download_image(raw_url: &str) -> Option<Vec<u8>> {
    download_validated_image(
        raw_url,
        configured_proxy_host().as_deref(),
        super::super::MAX_IMAGE_BYTES,
        &fetch_ureq,
    )
}

/// Status-aware failure for the hero/backdrop ladder: distinguishes 404,
/// 429 (with `Retry-After`), network and invalid-image outcomes so retry
/// policy never long-caches transient errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteFailure {
    pub kind: RetryKind,
    pub retry_after: Option<String>,
}

fn failure(kind: RetryKind) -> RemoteFailure {
    RemoteFailure {
        kind,
        retry_after: None,
    }
}

pub(crate) fn download_validated_image_classified(
    raw_url: &str,
    proxy_host: Option<&str>,
    max_bytes: u64,
    fetch: &ClassifiedFetch,
) -> Result<Vec<u8>, RemoteFailure> {
    let mut current =
        validate_remote_image_url(raw_url, proxy_host).ok_or(failure(RetryKind::Network))?;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let Some((response, retry_after)) = fetch(current.as_str(), max_bytes) else {
            return Err(failure(RetryKind::Network));
        };
        match response.status {
            200 => {
                if response.body.len() as u64 > max_bytes
                    || rejected_content_type(response.content_type.as_deref())
                    || super::super::image_extension(&response.body).is_none()
                {
                    return Err(failure(RetryKind::InvalidImage));
                }
                return Ok(response.body);
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = response.location.ok_or(failure(RetryKind::Network))?;
                let next = current
                    .join(&location)
                    .map_err(|_| failure(RetryKind::Network))?;
                current = validate_remote_image_url(next.as_str(), proxy_host)
                    .ok_or(failure(RetryKind::Network))?;
            }
            status => {
                return Err(RemoteFailure {
                    kind: RetryKind::from_status(status),
                    retry_after,
                })
            }
        }
    }
    Err(failure(RetryKind::Network))
}

pub(crate) fn safe_download_image_classified(raw_url: &str) -> Result<Vec<u8>, RemoteFailure> {
    download_validated_image_classified(
        raw_url,
        configured_proxy_host().as_deref(),
        super::super::MAX_IMAGE_BYTES,
        &fetch_ureq_with_headers,
    )
}

#[cfg(test)]
#[path = "artwork_download_tests.rs"]
mod tests;
