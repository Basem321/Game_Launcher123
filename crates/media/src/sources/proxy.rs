use super::{classify_http_status, url_encode, SourceOutcome};
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpTransport, MediaResult};
use radial_core::naming::NameCandidate;

pub fn resolve_proxy(
    raw_name: &str,
    proxy_base_url: &str,
    proxy_token: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    let base = proxy_base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: no proxy URL configured"),
        };
    }
    // BUG-074: the configured proxy is user infrastructure, but only
    // http(s) bases are ever contacted (a file:// or scheme-less base
    // would make the transport fetch arbitrary local targets).
    if !base.starts_with("http://") && !base.starts_with("https://") {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: proxy URL must be http(s)"),
        };
    }

    let joined: String = candidates
        .iter()
        .take(5)
        .map(|c| c.name.as_str())
        .collect::<Vec<_>>()
        .join("|");
    let url = format!(
        "{base}/resolve?name={}&candidates={}",
        url_encode(raw_name),
        url_encode(&joined)
    );
    let token = proxy_token.trim();
    let headers: Vec<(&str, &str)> = if token.is_empty() {
        Vec::new()
    } else {
        vec![("X-Radial-Token", token)]
    };
    let resp = match transport.get(&url, &headers) {
        Ok(r) => r,
        Err(e) => {
            return SourceOutcome::Failed {
                kind: MediaFailureKind::Network,
                reason: e,
            };
        }
    };
    if resp.status >= 400 {
        let (kind, reason) = classify_http_status(resp.status);
        return SourceOutcome::Failed { kind, reason };
    }
    let Ok(mut media) = serde_json::from_str::<MediaResult>(&resp.body) else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("proxy returned no match"),
        };
    };
    if !media.has_image() && !media.has_video() {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("proxy returned empty media"),
        };
    }
    if media.source.is_empty() {
        media.source = String::from("Proxy");
    }
    if media.image_source.is_empty() && media.has_image() {
        media.image_source = String::from("Proxy");
    }
    // BUG-076: cap stored candidate arrays from the proxy payload.
    media.background_candidates.truncate(20);
    media.video_ids.truncate(20);
    media.alternative_steam_matches.truncate(20);
    SourceOutcome::Found(media)
}
