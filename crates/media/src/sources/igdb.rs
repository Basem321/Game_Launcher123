use super::{classify_http_status, is_title_match, url_encode, SourceOutcome};
use crate::failure_cache::MediaFailureKind;
use crate::models::{GameMediaImageCandidate, HttpResponse, HttpTransport, MediaCredentials, MediaResult};
use crate::time::Clock;
use radial_core::naming::{NameCandidate, NameCleaner};
use serde_json::Value;

const MIN_INTERVAL_MS: i64 = 250; // 4 requests/sec max
const BACKOFF_MS: [i64; 2] = [300, 900];

#[derive(Debug, Default)]
pub struct IgdbClientState {
    token: Option<String>,
    token_client_id: Option<String>,
    token_expires_ms: i64,
    last_request_ms: Option<i64>,
    pub request_timestamps_ms: Vec<i64>,
}

impl IgdbClientState {
    pub fn invalidate_token(&mut self) {
        self.token = None;
        self.token_client_id = None;
        self.token_expires_ms = 0;
    }

    pub fn ensure_token(
        &mut self,
        client_id: &str,
        client_secret: &str,
        clock: &dyn Clock,
        transport: &dyn HttpTransport,
    ) -> Result<String, (MediaFailureKind, String)> {
        let id = client_id.trim();
        let sec = client_secret.trim();
        let now = clock.now_unix_ms();
        if let (Some(tok), Some(bound_id)) = (&self.token, &self.token_client_id) {
            if bound_id == id && now < self.token_expires_ms {
                return Ok(tok.clone());
            }
        }
        let body = format!(
            "client_id={}&client_secret={}&grant_type=client_credentials",
            url_encode(id),
            url_encode(sec)
        );
        let resp = transport
            .post(
                "https://id.twitch.tv/oauth2/token",
                &[("Content-Type", "application/x-www-form-urlencoded")],
                &body,
            )
            .map_err(|e| (MediaFailureKind::Network, e))?;
        if resp.status >= 400 {
            return Err(classify_http_status(resp.status));
        }
        let json: Value = serde_json::from_str(&resp.body)
            .map_err(|_| (MediaFailureKind::Network, String::from("invalid token JSON")))?;
        let token = json
            .get("access_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if token.is_empty() {
            return Err((MediaFailureKind::InvalidKey, String::from("empty access_token")));
        }
        let expires_in = json.get("expires_in").and_then(Value::as_i64).unwrap_or(3600);
        self.token = Some(token.clone());
        self.token_client_id = Some(id.to_owned());
        self.token_expires_ms = now + ((expires_in - 300).max(60) * 1000);
        Ok(token)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn post_with_rate_limit(
        &mut self,
        url: &str,
        body: &str,
        client_id: &str,
        token: &str,
        clock: &dyn Clock,
        sleep_fn: &dyn Fn(i64),
        transport: &dyn HttpTransport,
    ) -> Result<HttpResponse, (MediaFailureKind, String)> {
        for attempt in 0..=BACKOFF_MS.len() {
            let now = clock.now_unix_ms();
            if let Some(prev) = self.last_request_ms {
                let elapsed = now.saturating_sub(prev);
                if elapsed < MIN_INTERVAL_MS {
                    sleep_fn(MIN_INTERVAL_MS - elapsed);
                }
            }
            let sent_at = clock.now_unix_ms();
            self.last_request_ms = Some(sent_at);
            self.request_timestamps_ms.push(sent_at);

            let auth = format!("Bearer {token}");
            let headers = [
                ("Client-ID", client_id.trim()),
                ("Authorization", auth.as_str()),
            ];
            let resp = transport
                .post(url, &headers, body)
                .map_err(|e| (MediaFailureKind::Network, e))?;
            if resp.status == 429 {
                if let Some(&delay) = BACKOFF_MS.get(attempt) {
                    sleep_fn(delay);
                    continue;
                }
                return Err((MediaFailureKind::RateLimited, String::from("rate limited (429 after retries)")));
            }
            return Ok(resp);
        }
        Err((MediaFailureKind::RateLimited, String::from("rate limited (429 after retries)")))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_igdb(
    raw_name: &str,
    override_id: Option<&str>,
    candidates: &[NameCandidate],
    creds: &MediaCredentials,
    state: &mut IgdbClientState,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    if creds.igdb_client_id.trim().is_empty() || creds.igdb_client_secret.trim().is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: missing key"),
        };
    }

    let token = match state.ensure_token(&creds.igdb_client_id, &creds.igdb_client_secret, clock, transport) {
        Ok(t) => t,
        Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
    };

    if let Some(id) = override_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(num_id) = id.parse::<u64>() {
            let query = format!(
                "fields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id;\nwhere id = {num_id};"
            );
            let resp = match state.post_with_rate_limit(
                "https://api.igdb.com/v4/games",
                &query,
                &creds.igdb_client_id,
                &token,
                clock,
                sleep_fn,
                transport,
            ) {
                Ok(r) => r,
                Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
            };
            if resp.status >= 400 {
                let (kind, reason) = classify_http_status(resp.status);
                return SourceOutcome::Failed { kind, reason };
            }
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&resp.body) {
                if let Some(first) = arr.first() {
                    let mut media = map_igdb_game(first, raw_name);
                    media.igdb_game_id = num_id.to_string();
                    media.igdb_lookup_result = format!("manual override id {num_id}");
                    return SourceOutcome::Found(media);
                }
            }
        }
    }

    for candidate in candidates.iter().take(6) {
        let clean = NameCleaner::clean(&candidate.name);
        if clean.len() < 2 {
            continue;
        }
        let escaped = escape_igdb_query(&clean);
        let query = format!(
            "search \"{escaped}\";\nfields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id;\nwhere version_parent = null;\nlimit 5;"
        );
        let mut resp = match state.post_with_rate_limit(
            "https://api.igdb.com/v4/games",
            &query,
            &creds.igdb_client_id,
            &token,
            clock,
            sleep_fn,
            transport,
        ) {
            Ok(r) => r,
            Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
        };
        if resp.status == 401 {
            state.invalidate_token();
            if let Ok(fresh_token) =
                state.ensure_token(&creds.igdb_client_id, &creds.igdb_client_secret, clock, transport)
            {
                if let Ok(retry_resp) = state.post_with_rate_limit(
                    "https://api.igdb.com/v4/games",
                    &query,
                    &creds.igdb_client_id,
                    &fresh_token,
                    clock,
                    sleep_fn,
                    transport,
                ) {
                    resp = retry_resp;
                }
            }
        }
        if resp.status >= 400 {
            let (kind, reason) = classify_http_status(resp.status);
            return SourceOutcome::Failed { kind, reason };
        }
        let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&resp.body) else {
            continue;
        };
        if let Some(best) = arr
            .iter()
            .filter_map(|entry| {
                let entry_name = entry.get("name").and_then(Value::as_str)?;
                is_title_match(&candidate.name, entry_name, candidate.reduced)
                    .then(|| (score_igdb_match(&candidate.name, entry_name), entry))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, entry)| entry)
        {
            let mut media = map_igdb_game(best, raw_name);
            media.igdb_lookup_result = format!("matched with '{}'", candidate.name);
            return SourceOutcome::Found(media);
        }
    }

    SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no IGDB candidate match"),
    }
}

fn map_igdb_game(entry: &Value, fallback_title: &str) -> MediaResult {
    let mut media = MediaResult {
        title: entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(fallback_title)
            .to_owned(),
        ..Default::default()
    };
    if let Some(id) = entry.get("id").and_then(Value::as_u64) {
        media.igdb_game_id = id.to_string();
    }
    media.source = String::from("IGDB");
    media.description = entry
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    media.genre = entry
        .get("genres")
        .and_then(Value::as_array)
        .map(|genres| {
            genres
                .iter()
                .filter_map(|g| g.get("name").and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();

    let mut urls = Vec::new();
    for field in ["artworks", "screenshots"] {
        if let Some(arr) = entry.get(field).and_then(Value::as_array) {
            for item in arr {
                if let Some(img_id) = item.get("image_id").and_then(Value::as_str) {
                    urls.push(format!("https://images.igdb.com/igdb/image/upload/t_1080p/{img_id}.jpg"));
                }
            }
        }
    }
    if let Some(cover_id) = entry.get("cover").and_then(|c| c.get("image_id")).and_then(Value::as_str) {
        media.cover_url = format!("https://images.igdb.com/igdb/image/upload/t_cover_big/{cover_id}.jpg");
        if urls.is_empty() {
            urls.push(format!("https://images.igdb.com/igdb/image/upload/t_1080p/{cover_id}.jpg"));
        }
    }
    if let Some(first_url) = urls.first() {
        media.hero_url = first_url.clone();
        media.poster_url = first_url.clone();
        media.image_source = String::from("IGDB");
    }
    for url in urls {
        media.background_candidates.push(GameMediaImageCandidate {
            url,
            source: String::from("IGDB"),
            is_panoramic_fallback: false,
            width: 1920,
            height: 1080,
            score: 8.0,
        });
    }

    if let Some(videos) = entry.get("videos").and_then(Value::as_array) {
        for v in videos.iter().take(3) {
            if let Some(vid) = v.get("video_id").and_then(Value::as_str) {
                media.video_ids.push(vid.to_owned());
            }
        }
    }
    if let Some(first_vid) = media.video_ids.first() {
        media.video_url = first_vid.clone();
        media.video_type = String::from("youtube");
        media.video_source = String::from("IGDB");
    } else {
        media.video_source = String::from("none");
    }
    media
}

pub fn escape_igdb_query(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

fn score_igdb_match(candidate: &str, entry_name: &str) -> u32 {
    let nc = radial_core::naming::NameNormalizer::normalize(candidate);
    let ne = radial_core::naming::NameNormalizer::normalize(entry_name);
    if !nc.is_empty() && nc == ne {
        return 1000;
    }
    if candidate.eq_ignore_ascii_case(entry_name) {
        return 900;
    }
    if !nc.is_empty() && ne.starts_with(&nc) {
        return 500_u32.saturating_sub((ne.len().saturating_sub(nc.len())) as u32);
    }
    100_u32.saturating_sub(ne.len().abs_diff(nc.len()) as u32)
}
