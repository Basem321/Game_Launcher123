/// Base URLs for external media providers.
///
/// Production builds always construct [`Default`] (the official HTTPS
/// provider URLs) and never accept URL overrides from settings,
/// environment variables, or the frontend. Tests construct custom
/// instances to run the real provider clients and `UreqTransport`
/// against isolated local mock HTTP servers.
#[derive(Debug, Clone)]
pub(crate) struct ProviderEndpoints {
    pub steam_store_base: String,
    pub steam_browse_base: String,
    pub steam_cdn_base: String,
    pub steam_shared_cdn_base: String,
    pub twitch_oauth_url: String,
    pub igdb_api_base: String,
    pub igdb_image_base: String,
    pub sgdb_api_base: String,
    pub wikipedia_api_base: String,
}

impl Default for ProviderEndpoints {
    fn default() -> Self {
        Self {
            steam_store_base: String::from("https://store.steampowered.com"),
            steam_browse_base: String::from("https://api.steampowered.com"),
            steam_cdn_base: String::from("https://cdn.akamai.steamstatic.com"),
            steam_shared_cdn_base: String::from("https://shared.akamai.steamstatic.com"),
            twitch_oauth_url: String::from("https://id.twitch.tv/oauth2/token"),
            igdb_api_base: String::from("https://api.igdb.com"),
            igdb_image_base: String::from("https://images.igdb.com"),
            sgdb_api_base: String::from("https://www.steamgriddb.com"),
            wikipedia_api_base: String::from("https://en.wikipedia.org"),
        }
    }
}

#[cfg(test)]
impl ProviderEndpoints {
    pub fn for_mock_base(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self {
            steam_store_base: format!("{base}/steam"),
            steam_browse_base: format!("{base}/steamapi"),
            steam_cdn_base: format!("{base}/steamcdn"),
            steam_shared_cdn_base: format!("{base}/steamshared"),
            twitch_oauth_url: format!("{base}/oauth2/token"),
            igdb_api_base: format!("{base}/igdb"),
            igdb_image_base: format!("{base}/igdbimg"),
            sgdb_api_base: format!("{base}/sgdb"),
            wikipedia_api_base: format!("{base}/wiki"),
        }
    }
}
