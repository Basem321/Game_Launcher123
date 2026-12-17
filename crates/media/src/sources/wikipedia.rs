use super::endpoints::ProviderEndpoints;
use super::{classify_http_status, title_similarity, url_encode, SourceOutcome};
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpTransport, MediaResult};
use radial_core::naming::NameCandidate;
use serde_json::Value;

const WIKI_MIN_SIMILARITY: f64 = 0.85;

pub fn resolve_wikipedia(
    raw_name: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    resolve_wikipedia_with_endpoints(
        raw_name,
        candidates,
        transport,
        &ProviderEndpoints::default(),
    )
}

pub(crate) fn resolve_wikipedia_with_endpoints(
    raw_name: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    // BUG-077: first transient failure is remembered; later candidates
    // still get their chance.
    let api_base = endpoints.wikipedia_api_base.trim_end_matches('/');
    let mut first_failure: Option<SourceOutcome> = None;
    for candidate in candidates.iter().take(4) {
        let slug = url_encode(&candidate.name.replace(' ', "_"));
        let url = format!("{api_base}/api/rest_v1/page/summary/{slug}");
        let resp = match transport.get(&url, &[]) {
            Ok(r) => r,
            Err(e) => {
                if first_failure.is_none() {
                    first_failure = Some(SourceOutcome::Failed {
                        kind: MediaFailureKind::Network,
                        reason: e,
                    });
                }
                continue;
            }
        };
        if resp.status == 404 {
            continue;
        }
        if resp.status >= 400 {
            if first_failure.is_none() {
                let (kind, reason) = classify_http_status(resp.status);
                first_failure = Some(SourceOutcome::Failed { kind, reason });
            }
            continue;
        }
        let Ok(json) = serde_json::from_str::<Value>(&resp.body) else {
            continue;
        };
        let title = json.get("title").and_then(Value::as_str).unwrap_or("");
        if title_similarity(&candidate.name, title) < WIKI_MIN_SIMILARITY {
            continue;
        }
        let extract = json.get("extract").and_then(Value::as_str).unwrap_or("");
        let img = json
            .get("originalimage")
            .and_then(|v| v.get("source"))
            .and_then(Value::as_str)
            .or_else(|| {
                json.get("thumbnail")
                    .and_then(|v| v.get("source"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("");
        if img.is_empty() && extract.is_empty() {
            continue;
        }
        let media = MediaResult {
            title: if title.is_empty() {
                raw_name.to_owned()
            } else {
                title.to_owned()
            },
            source: String::from("Wikipedia"),
            description: extract.to_owned(),
            hero_url: img.to_owned(),
            poster_url: img.to_owned(),
            image_source: if img.is_empty() {
                String::new()
            } else {
                String::from("Wikipedia")
            },
            video_source: String::from("none"),
            ..Default::default()
        };
        return SourceOutcome::Found(media);
    }

    first_failure.unwrap_or(SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no Wikipedia summary match"),
    })
}
