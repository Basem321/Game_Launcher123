use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct GameMediaImageCandidate {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub is_panoramic_fallback: bool,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct SteamMediaAlternative {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub similarity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaResult {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub igdb_game_id: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub hero_url: String,
    #[serde(default)]
    pub poster_url: String,
    #[serde(default)]
    pub logo_url: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub video_url: String,
    #[serde(default)]
    pub video_type: String,
    #[serde(default)]
    pub video_ids: Vec<String>,
    #[serde(default)]
    pub local_hero_path: String,
    #[serde(default)]
    pub local_logo_path: String,
    #[serde(default)]
    pub cached_at: String,
    #[serde(default)]
    pub lookup_version: i32,
    #[serde(default)]
    pub background_candidates: Vec<GameMediaImageCandidate>,
    #[serde(default)]
    pub alternative_steam_matches: Vec<SteamMediaAlternative>,
    #[serde(default)]
    pub image_source: String,
    #[serde(default)]
    pub video_source: String,
    #[serde(default)]
    pub steam_grid_db_game_id: String,
    #[serde(default = "default_dominant_color")]
    pub dominant_color: String,
    #[serde(default)]
    pub is_panoramic_background: bool,
    #[serde(default)]
    pub steam_lookup_result: String,
    #[serde(default)]
    pub igdb_lookup_result: String,
    #[serde(default)]
    pub steam_grid_db_lookup_result: String,
}

fn default_dominant_color() -> String {
    String::from("#191624")
}

impl Default for MediaResult {
    fn default() -> Self {
        Self {
            title: String::new(),
            app_id: String::new(),
            igdb_game_id: String::new(),
            source: String::new(),
            genre: String::new(),
            description: String::new(),
            hero_url: String::new(),
            poster_url: String::new(),
            logo_url: String::new(),
            cover_url: String::new(),
            video_url: String::new(),
            video_type: String::new(),
            video_ids: Vec::new(),
            local_hero_path: String::new(),
            local_logo_path: String::new(),
            cached_at: String::new(),
            lookup_version: 6,
            background_candidates: Vec::new(),
            alternative_steam_matches: Vec::new(),
            image_source: String::new(),
            video_source: String::new(),
            steam_grid_db_game_id: String::new(),
            dominant_color: default_dominant_color(),
            is_panoramic_background: false,
            steam_lookup_result: String::new(),
            igdb_lookup_result: String::new(),
            steam_grid_db_lookup_result: String::new(),
        }
    }
}

impl MediaResult {
    pub fn has_image(&self) -> bool {
        !self.hero_url.trim().is_empty()
            || !self.poster_url.trim().is_empty()
            || !self.cover_url.trim().is_empty()
            || !self.local_hero_path.trim().is_empty()
    }

    pub fn has_video(&self) -> bool {
        !self.video_url.trim().is_empty() || !self.video_ids.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct OverrideEntry {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub igdb_game_id: String,
    #[serde(default)]
    pub steam_grid_db_game_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct CachedResolution {
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub cached_at: String,
    #[serde(default)]
    pub resolver_version: i32,
}

#[derive(Debug, Clone, Default)]
pub struct MediaCredentials {
    pub igdb_client_id: String,
    pub igdb_client_secret: String,
    pub steam_grid_db_api_key: String,
    pub media_proxy_url: String,
}

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

pub trait HttpTransport: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String>;
    fn post(&self, url: &str, headers: &[(&str, &str)], body: &str)
        -> Result<HttpResponse, String>;
}

#[derive(Debug, Default)]
pub struct UreqTransport;

impl HttpTransport for UreqTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        let mut req = ureq::get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.call())
    }

    fn post(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<HttpResponse, String> {
        let mut req = ureq::post(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        map_ureq(req.send_string(body))
    }
}

fn map_ureq(res: Result<ureq::Response, ureq::Error>) -> Result<HttpResponse, String> {
    match res {
        Ok(resp) => {
            let status = resp.status();
            let body = resp.into_string().unwrap_or_default();
            Ok(HttpResponse { status, body })
        }
        Err(ureq::Error::Status(status, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            Ok(HttpResponse { status, body })
        }
        Err(e) => Err(format!("network: {e}")),
    }
}
