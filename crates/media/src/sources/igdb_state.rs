use super::classify_http_status;
use super::url_encode;
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpResponse, HttpTransport};
use crate::time::Clock;
use serde_json::Value;

const MIN_INTERVAL_MS: i64 = 250;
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
        self.ensure_token_at(
            "https://id.twitch.tv/oauth2/token",
            client_id,
            client_secret,
            clock,
            transport,
        )
    }

    pub(crate) fn ensure_token_at(
        &mut self,
        oauth_url: &str,
        client_id: &str,
        client_secret: &str,
        clock: &dyn Clock,
        transport: &dyn HttpTransport,
    ) -> Result<String, (MediaFailureKind, String)> {
        let id = client_id.trim();
        let sec = client_secret.trim();
        let now = clock.now_unix_ms();
        // BUG-062: bind the cached token to (client_id, client_secret)
        // so rotating the secret with the same id cannot reuse a
        // token minted under the old secret.
        let fingerprint = format!("{id}\u{1f}{sec}");
        if let (Some(tok), Some(bound)) = (&self.token, &self.token_client_id) {
            if bound == &fingerprint && now < self.token_expires_ms {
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
                oauth_url,
                &[("Content-Type", "application/x-www-form-urlencoded")],
                &body,
            )
            .map_err(|e| (MediaFailureKind::Network, e))?;
        if resp.status >= 400 {
            return Err(classify_http_status(resp.status));
        }
        let json: Value = serde_json::from_str(&resp.body).map_err(|_| {
            (
                MediaFailureKind::Network,
                String::from("invalid token JSON"),
            )
        })?;
        let token = json
            .get("access_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if token.is_empty() {
            return Err((
                MediaFailureKind::InvalidKey,
                String::from("empty access_token"),
            ));
        }
        let expires_in = json
            .get("expires_in")
            .and_then(Value::as_i64)
            .unwrap_or(3600);
        self.token = Some(token.clone());
        self.token_client_id = Some(fingerprint);
        // BUG-062: tokens with <=300s nominal life are not cached for
        // a fictive 60s (that guaranteed a 401 round-trip); saturating
        // arithmetic instead of overflow-prone subtraction.
        self.token_expires_ms = if expires_in > 300 {
            now.saturating_add((expires_in - 300).saturating_mul(1000))
        } else {
            now
        };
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
            // BUG-062: prune timestamps older than the rate window â€”
            // the list previously grew without bound for the process life.
            self.request_timestamps_ms
                .retain(|ts| *ts > sent_at.saturating_sub(60_000));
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
                    // BUG-061: honor server Retry-After when present
                    // (bounded), else the fixed backoff ladder.
                    let retry_after_ms = resp
                        .retry_after_secs
                        .map(|s| (s.saturating_mul(1000)).clamp(300, 30_000) as i64);
                    sleep_fn(retry_after_ms.unwrap_or(delay).max(delay));
                    continue;
                }
                return Err((
                    MediaFailureKind::RateLimited,
                    String::from("rate limited (429 after retries)"),
                ));
            }
            return Ok(resp);
        }
        Err((
            MediaFailureKind::RateLimited,
            String::from("rate limited (429 after retries)"),
        ))
    }
}
