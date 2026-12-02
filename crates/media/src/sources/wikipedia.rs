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
    for candidate in candidates.iter().take(4) {
        let slug = url_encode(&candidate.name.replace(' ', "_"));
        let url = format!("https://en.wikipedia.org/api/rest_v1/page/summary/{slug}");
        let resp = match transport.get(&url, &[]) {
            Ok(r) => r,
            Err(e) => {
                return SourceOutcome::Failed {
                    kind: MediaFailureKind::Network,
                    reason: e,
                };
            }
        };
        if resp.status == 404 {
            continue;
        }
        if resp.status >= 400 {
            let (kind, reason) = classify_http_status(resp.status);
            return SourceOutcome::Failed { kind, reason };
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
        let mut media = MediaResult::default();
        media.title = if title.is_empty() { raw_name.to_owned() } else { title.to_owned() };
        media.source = String::from("Wikipedia");
        media.description = extract.to_owned();
        media.hero_url = img.to_owned();
        media.poster_url = img.to_owned();
        media.image_source = if img.is_empty() {
            String::new()
        } else {
            String::from("Wikipedia")
        };
        media.video_source = String::from("none");
        return SourceOutcome::Found(media);
    }

    SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no Wikipedia summary match"),
    }
}
