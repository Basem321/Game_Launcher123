//! Validated remote artwork downloads: HTTPS-only, host
//! allowlist, manual redirect re-validation, size/magic caps.

const ALLOWED_REMOTE_SUFFIXES: &[&str] = &[
    "steamstatic.com",
    "akamaized.net",
    "igdb.com",
    "steamgriddb.com",
    "wikimedia.org",
    "wikipedia.org",
];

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

/// Download a validated remote image: manual redirect handling
/// (each hop re-validated), strict size cap, magic-byte check.
/// No credentials are ever attached.
pub(crate) fn safe_download_image(raw_url: &str) -> Option<Vec<u8>> {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout_read(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .redirects(0)
            .build()
    });
    let proxy_host = configured_proxy_host();
    let mut current = validate_remote_image_url(raw_url, proxy_host.as_deref())?;
    for _ in 0..=3 {
        let resp = match agent
            .get(current.as_str())
            .set("User-Agent", "RadialLauncher")
            .call()
        {
            Ok(resp) => resp,
            Err(ureq::Error::Status(_, resp)) => resp,
            Err(_) => return None,
        };
        match resp.status() {
            200 => {
                use std::io::Read;
                let mut bytes = Vec::new();
                resp.into_reader()
                    .take(super::super::MAX_IMAGE_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .ok()?;
                if bytes.len() as u64 > super::super::MAX_IMAGE_BYTES
                    || super::super::image_extension(&bytes).is_none()
                {
                    return None;
                }
                return Some(bytes);
            }
            301 | 302 | 303 | 307 | 308 => {
                let location = resp.header("Location")?.to_owned();
                let next = current.join(&location).ok()?;
                current = validate_remote_image_url(next.as_str(), proxy_host.as_deref())?;
            }
            _ => return None,
        }
    }
    None
}
