pub mod cache;
pub mod failure_cache;
pub mod models;
pub mod resolver;
pub mod sources;
pub mod time;

#[path = "Secrets.rs"]
pub mod secrets;

use models::MediaCredentials;

pub fn default_credentials() -> MediaCredentials {
    MediaCredentials {
        igdb_client_id: secrets::DEFAULT_IGDB_CLIENT_ID.to_owned(),
        igdb_client_secret: secrets::DEFAULT_IGDB_CLIENT_SECRET.to_owned(),
        steam_grid_db_api_key: secrets::DEFAULT_STEAMGRIDDB_API_KEY.to_owned(),
        media_proxy_url: String::new(),
    }
}
