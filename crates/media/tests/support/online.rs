//! Shared mock transport + Worker JSON builders for online media tests.
#![allow(dead_code)]

use radial_media::models::{HttpResponse, HttpTransport};
use radial_media::online::OnlineMediaConfig;
use std::path::PathBuf;
use std::sync::Mutex;

pub type MockReply = (u16, String, Option<u64>);
pub type RecordedCall = (String, Vec<(String, String)>);

pub struct RouteMock {
    handler: Box<dyn Fn(&str) -> MockReply + Send + Sync>,
    calls: Mutex<Vec<RecordedCall>>,
}

impl RouteMock {
    pub fn new(handler: impl Fn(&str) -> MockReply + Send + Sync + 'static) -> Self {
        Self {
            handler: Box::new(handler),
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn urls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(u, _)| u.clone())
            .collect()
    }

    pub fn count(&self, needle: &str) -> usize {
        self.urls()
            .iter()
            .filter(|url| url.contains(needle))
            .count()
    }

    pub fn headers_for(&self, needle: &str) -> Option<Vec<(String, String)>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .find(|(url, _)| url.contains(needle))
            .map(|(_, headers)| headers.clone())
    }
}

impl HttpTransport for RouteMock {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.calls.lock().unwrap().push((
            url.to_owned(),
            headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        ));
        let (status, body, retry_after_secs) = (self.handler)(url);
        Ok(HttpResponse {
            status,
            body,
            retry_after_secs,
        })
    }

    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        self.get(url, headers)
    }
}

pub fn online_config() -> OnlineMediaConfig {
    OnlineMediaConfig {
        enabled: true,
        worker_url: "https://media.example".into(),
        install_id: "install-test-1234".into(),
    }
}

pub fn online_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-media/online")
        .join(format!("{tag}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

pub fn match_body(candidates: &[(&str, &str, f64)]) -> String {
    let items: Vec<String> = candidates
        .iter()
        .map(|(id, name, score)| {
            format!(
                r#"{{"id":{},"name":{},"releaseYear":2011,"score":{score}}}"#,
                json_string(id),
                json_string(name)
            )
        })
        .collect();
    format!(r#"{{"schema":1,"candidates":[{}]}}"#, items.join(","))
}

pub fn game_body(
    id: &str,
    name: &str,
    summary: &str,
    cover: Option<&str>,
    artworks: &[(&str, i32, i32)],
) -> String {
    let cover_json = cover
        .map(|image_id| format!(r#"{{"imageId":{}}}"#, json_string(image_id)))
        .unwrap_or_else(|| "null".to_owned());
    let art_json: Vec<String> = artworks
        .iter()
        .map(|(image_id, w, h)| {
            format!(
                r#"{{"imageId":{},"width":{w},"height":{h}}}"#,
                json_string(image_id)
            )
        })
        .collect();
    format!(
        r#"{{"schema":1,"id":{},"name":{},"summary":{},"genres":["Action","Adventure"],"releaseYear":2011,"developers":["Dev"],"publishers":["Pub"],"cover":{cover_json},"artworks":[{}],"screenshots":[],"url":{}}}"#,
        json_string(id),
        json_string(name),
        json_string(summary),
        art_json.join(","),
        json_string(&format!("https://www.igdb.com/games/{id}"))
    )
}

pub fn sgdb_match_body(id: &str, name: &str) -> String {
    format!(
        r#"{{"schema":1,"gameId":{},"name":{}}}"#,
        json_string(id),
        json_string(name)
    )
}

pub fn sgdb_art_body(
    id: &str,
    heroes: &[(&str, i32, i32, f64)],
    grids: &[(&str, i32, i32, f64)],
    logos: &[&str],
) -> String {
    let item = |(url, w, h, score): &(&str, i32, i32, f64)| {
        format!(
            r#"{{"url":{},"width":{w},"height":{h},"style":"no_logo","score":{score}}}"#,
            json_string(url)
        )
    };
    let hero_json: Vec<String> = heroes.iter().map(item).collect();
    let grid_json: Vec<String> = grids.iter().map(item).collect();
    let logo_json: Vec<String> = logos
        .iter()
        .map(|url| format!(r#"{{"url":{}}}"#, json_string(url)))
        .collect();
    format!(
        r#"{{"schema":1,"gameId":{},"heroes":[{}],"grids":[{}],"logos":[{}]}}"#,
        json_string(id),
        hero_json.join(","),
        grid_json.join(","),
        logo_json.join(",")
    )
}

pub fn steam_store_body(items: &[(&str, &str)]) -> String {
    let entries: Vec<String> = items
        .iter()
        .map(|(id, name)| format!(r#"{{"id":{id},"name":{}}}"#, json_string(name)))
        .collect();
    format!(r#"{{"items":[{}]}}"#, entries.join(","))
}

pub fn steam_app_body(app_id: &str, name: &str, short: &str) -> String {
    format!(
        r#"{{"{app_id}":{{"success":true,"data":{{"name":{},"short_description":{},"genres":[{{"description":"Action"}}],"header_image":"https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg","movies":[{{"hls_h264":"","mp4":{{"max":"https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/movie.mp4"}}}}]}}}}}}"#,
        json_string(name),
        json_string(short)
    )
}

pub fn ok(body: impl Into<String>) -> MockReply {
    (200, body.into(), None)
}

pub fn not_found() -> MockReply {
    (
        404,
        String::from(r#"{"schema":1,"error":"not_found"}"#),
        None,
    )
}

pub fn status(code: u16, retry_after: Option<u64>) -> MockReply {
    (
        code,
        String::from(r#"{"schema":1,"error":"upstream"}"#),
        retry_after,
    )
}

/// Sleep function that only advances the fake clock (no recording).
pub fn no_sleep(clock: &radial_media::time::FakeClock) -> impl Fn(i64) + '_ {
    move |ms: i64| clock.advance_ms(ms)
}

pub fn load_resolver<'a>(
    dir: &std::path::Path,
    clock: &'a radial_media::time::FakeClock,
    transport: &'a RouteMock,
    sleep_fn: &'a dyn Fn(i64),
    online: OnlineMediaConfig,
) -> radial_media::resolver::MediaResolver<'a> {
    radial_media::resolver::MediaResolver::load(
        radial_media::cache::MediaPaths::from_dir(dir.to_path_buf()),
        radial_media::models::MediaCredentials::default(),
        clock,
        transport,
        sleep_fn,
    )
    .with_online(online, radial_media::worker_client::CircuitBreaker::new())
}
