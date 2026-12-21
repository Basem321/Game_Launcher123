//! Online media service configuration (public Worker URL + install id).
//!
//! The Worker URL is public and baked into release builds through the
//! `RADIAL_MEDIA_PROXY_URL` compile-time environment variable. Empty means
//! the online source is silently disabled and only keyless sources run.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

/// Public Worker base URL baked at compile time (empty when not configured).
pub const DEFAULT_WORKER_URL: &str = match option_env!("RADIAL_MEDIA_PROXY_URL") {
    Some(value) => value,
    None => "",
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnlineMediaConfig {
    /// User setting "Use online media service" (default true).
    pub enabled: bool,
    /// Normalized Worker base URL; empty disables the online source.
    pub worker_url: String,
    /// Random per-install hint sent as `X-Radial-Install-Id`.
    pub install_id: String,
}

impl OnlineMediaConfig {
    pub fn worker_active(&self) -> bool {
        self.enabled && !self.worker_url.trim().is_empty()
    }
}

/// Accept only `https://` origins (or `http://localhost` / `http://127.0.0.1`
/// for local `wrangler dev`). Userinfo, queries, fragments, paths, whitespace
/// and control characters are rejected; anything invalid becomes empty, which
/// disables the online source instead of sending titles somewhere unexpected.
pub fn normalize_worker_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() || trimmed.len() > 200 {
        return String::new();
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '@' | '\\'))
    {
        return String::new();
    }
    let (scheme, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        ("http", rest)
    } else {
        return String::new();
    };
    if rest.is_empty() || rest.contains('/') {
        return String::new();
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
    {
        return String::new();
    }
    if let Some(port) = port {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || port.len() > 5 {
            return String::new();
        }
        if port.parse::<u32>().map_or(true, |p| p == 0 || p > 65_535) {
            return String::new();
        }
    }
    let host_lower = host.to_ascii_lowercase();
    if scheme == "http" {
        let local = host_lower == "localhost" || host_lower == "127.0.0.1";
        if !local {
            return String::new();
        }
    } else if host_lower == "localhost" || host_lower == "127.0.0.1" {
        // HTTPS on localhost is fine too.
    }
    format!("{scheme}://{rest}")
}

/// Worker install-id validation (mirrors the Worker's own check).
pub fn valid_install_id(raw: &str) -> bool {
    let len = raw.len();
    (8..=64).contains(&len)
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Random per-install identifier (32 lowercase hex chars). Uses the standard
/// library's OS-seeded `RandomState` plus time and process entropy; it is a
/// privacy hint, not a secret or authentication token.
pub fn generate_install_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = String::with_capacity(32);
    for round in 0u8..2 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u128(now);
        hasher.write_u32(std::process::id());
        hasher.write_u8(round);
        hasher.write_u64(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(u64::from(round) + 1));
        let value = hasher.finish();
        out.push_str(&format!("{value:016x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_url_normalization_accepts_https_and_local_dev_only() {
        assert_eq!(
            normalize_worker_url("  https://radial-media.example.workers.dev/ "),
            "https://radial-media.example.workers.dev"
        );
        assert_eq!(
            normalize_worker_url("http://localhost:8787/"),
            "http://localhost:8787"
        );
        assert_eq!(
            normalize_worker_url("http://127.0.0.1:8787"),
            "http://127.0.0.1:8787"
        );
        for bad in [
            "",
            "http://example.com",
            "ftp://example.com",
            "https://user:pass@example.com",
            "https://example.com/path",
            "https://example.com?x=1",
            "https://example.com#frag",
            "https://exa mple.com",
            "https://",
            "https://evil..example.com",
            "javascript:alert(1)",
        ] {
            assert_eq!(normalize_worker_url(bad), "", "reject {bad:?}");
        }
    }

    #[test]
    fn install_ids_are_random_valid_and_resettable() {
        let a = generate_install_id();
        let b = generate_install_id();
        assert_eq!(a.len(), 32);
        assert!(valid_install_id(&a));
        assert!(valid_install_id(&b));
        assert_ne!(a, b);
        assert!(!valid_install_id("short"));
        assert!(!valid_install_id("has spaces inside"));
    }

    #[test]
    fn worker_active_requires_toggle_and_url() {
        let mut cfg = OnlineMediaConfig {
            enabled: true,
            worker_url: "https://media.example".into(),
            install_id: "install-1234".into(),
        };
        assert!(cfg.worker_active());
        cfg.enabled = false;
        assert!(!cfg.worker_active());
        cfg.enabled = true;
        cfg.worker_url = String::new();
        assert!(!cfg.worker_active());
    }
}
