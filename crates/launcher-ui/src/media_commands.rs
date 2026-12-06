use crate::launcher_settings::{data_dir, LauncherSettings};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use radial_core::naming::{NameCandidateGenerator, NameCleaner};
use radial_media::cache::MediaPaths;
use radial_media::models::{HttpTransport, UreqTransport};
use radial_media::resolver::MediaResolver;
use radial_media::sources::igdb::IgdbClientState;
use radial_media::sources::url_encode;
use radial_media::time::SystemClock;
use std::collections::HashMap;
use std::ffi::c_void;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCredentialStatus {
    igdb_credentials_configured: bool,
    steam_grid_db_key_configured: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamSearchHit {
    app_id: String,
    name: String,
    capsule_url: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSearchHit {
    id: String,
    name: String,
    capsule_url: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaConnectionTest {
    igdb_ok: bool,
    igdb_message: String,
    steam_grid_db_ok: bool,
    steam_grid_db_message: String,
}

#[tauri::command]
pub async fn get_cached_media() -> Result<HashMap<String, serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        std::fs::read_to_string(data_dir().join("Cache").join("cache.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_media_credential_status() -> Result<MediaCredentialStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let credentials = load_media_credentials();
        MediaCredentialStatus {
            igdb_credentials_configured: !credentials.igdb_client_id.trim().is_empty()
                && !credentials.igdb_client_secret.trim().is_empty(),
            steam_grid_db_key_configured: !credentials.steam_grid_db_api_key.trim().is_empty(),
        }
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn test_media_connections(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
) -> Result<MediaConnectionTest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        test_media_connections_sync(igdb_client_id, igdb_client_secret, steam_grid_db_api_key)
    })
    .await
    .map_err(|err| err.to_string())
}

fn test_media_connections_sync(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
) -> MediaConnectionTest {
    let mut credentials = load_media_credentials();
    if !igdb_client_id.trim().is_empty() {
        credentials.igdb_client_id = igdb_client_id.trim().to_owned();
    }
    if !igdb_client_secret.trim().is_empty() {
        credentials.igdb_client_secret = igdb_client_secret.trim().to_owned();
    }
    if !steam_grid_db_api_key.trim().is_empty() {
        credentials.steam_grid_db_api_key = steam_grid_db_api_key.trim().to_owned();
    }

    let igdb_id = credentials.igdb_client_id;
    let igdb_secret = credentials.igdb_client_secret;
    let sgdb_key = credentials.steam_grid_db_api_key;
    let igdb_thread = std::thread::spawn(move || test_igdb_connection(&igdb_id, &igdb_secret));
    let sgdb_thread = std::thread::spawn(move || test_sgdb_connection(&sgdb_key));
    let (igdb_ok, igdb_message) = igdb_thread
        .join()
        .unwrap_or_else(|_| (false, "network error".to_owned()));
    let (steam_grid_db_ok, steam_grid_db_message) = sgdb_thread
        .join()
        .unwrap_or_else(|_| (false, "network error".to_owned()));
    MediaConnectionTest {
        igdb_ok,
        igdb_message,
        steam_grid_db_ok,
        steam_grid_db_message,
    }
}

fn test_igdb_connection(client_id: &str, client_secret: &str) -> (bool, String) {
    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return (false, "missing key".to_owned());
    }
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut state = IgdbClientState::default();
    let token = match state.ensure_token(client_id, client_secret, &clock, &transport) {
        Ok(token) => token,
        Err((kind, _)) => return (false, media_failure_label(kind)),
    };
    let delay = |millis: i64| {
        if millis > 0 {
            std::thread::sleep(std::time::Duration::from_millis(millis as u64));
        }
    };
    let response = match state.post_with_rate_limit(
        "https://api.igdb.com/v4/games",
        "fields id; limit 1;",
        client_id,
        &token,
        &clock,
        &delay,
        &transport,
    ) {
        Ok(response) => response,
        Err((kind, _)) => return (false, media_failure_label(kind)),
    };
    if response.status < 400 {
        (true, "OK".to_owned())
    } else {
        (false, media_status_label(response.status))
    }
}

fn test_sgdb_connection(api_key: &str) -> (bool, String) {
    if api_key.trim().is_empty() {
        return (false, "missing key".to_owned());
    }
    let authorization = format!("Bearer {}", api_key.trim());
    let response = UreqTransport.get(
        "https://www.steamgriddb.com/api/v2/me",
        &[("Authorization", authorization.as_str())],
    );
    match response {
        Ok(response) if response.status < 400 => (true, "OK".to_owned()),
        Ok(response) => (false, media_status_label(response.status)),
        Err(_) => (false, "network error".to_owned()),
    }
}

fn media_status_label(status: u16) -> String {
    match status {
        400 => "invalid key (400)".to_owned(),
        401 => "invalid key (401)".to_owned(),
        403 => "invalid key (403)".to_owned(),
        429 => "rate limited (429)".to_owned(),
        _ => format!("HTTP {status}"),
    }
}

fn media_failure_label(kind: radial_media::failure_cache::MediaFailureKind) -> String {
    match kind {
        radial_media::failure_cache::MediaFailureKind::InvalidKey => "invalid key".to_owned(),
        radial_media::failure_cache::MediaFailureKind::RateLimited => {
            "rate limited (429)".to_owned()
        }
        radial_media::failure_cache::MediaFailureKind::Network => "network error".to_owned(),
        radial_media::failure_cache::MediaFailureKind::NotFound => "no results".to_owned(),
        radial_media::failure_cache::MediaFailureKind::NotAGame => "no results".to_owned(),
    }
}

#[tauri::command]
pub async fn set_media_credentials(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
    clear_igdb: bool,
    clear_sgdb: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_media_credentials_sync(
            igdb_client_id,
            igdb_client_secret,
            steam_grid_db_api_key,
            clear_igdb,
            clear_sgdb,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

fn set_media_credentials_sync(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
    clear_igdb: bool,
    clear_sgdb: bool,
) -> Result<(), String> {
    let path = data_dir().join("settings.json");
    let mut value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let object = value
        .as_object_mut()
        .ok_or_else(|| "settings.json root must be an object".to_owned())?;

    if clear_igdb {
        object.remove("IgdbClientId");
        object.remove("IgdbClientSecretEncrypted");
        object.remove("IgdbClientSecret");
        object.insert(
            "IgdbCredentialsConfigured".into(),
            serde_json::Value::Bool(false),
        );
    } else {
        let id = igdb_client_id.trim();
        let secret = igdb_client_secret.trim();
        if !id.is_empty() {
            object.insert("IgdbClientId".into(), serde_json::json!(id));
        }
        if !secret.is_empty() {
            let encrypted = protect_dpapi(secret)
                .ok_or_else(|| "Windows could not protect the IGDB credential".to_owned())?;
            object.insert(
                "IgdbClientSecretEncrypted".into(),
                serde_json::json!(encrypted),
            );
            object.remove("IgdbClientSecret");
            object.insert(
                "IgdbCredentialsConfigured".into(),
                serde_json::Value::Bool(true),
            );
        }
    }

    if clear_sgdb {
        object.remove("SteamGridDbApiKeyEncrypted");
        object.remove("SteamGridDbApiKey");
        object.insert(
            "SteamGridDbKeyConfigured".into(),
            serde_json::Value::Bool(false),
        );
    } else {
        let key = steam_grid_db_api_key.trim();
        if !key.is_empty() {
            let encrypted = protect_dpapi(key)
                .ok_or_else(|| "Windows could not protect the SteamGridDB credential".to_owned())?;
            object.insert(
                "SteamGridDbApiKeyEncrypted".into(),
                serde_json::json!(encrypted),
            );
            object.remove("SteamGridDbApiKey");
            object.insert(
                "SteamGridDbKeyConfigured".into(),
                serde_json::Value::Bool(true),
            );
        }
    }

    std::fs::create_dir_all(data_dir()).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn search_steam_matches(query: String) -> Result<Vec<SteamSearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || search_steam_matches_sync(query))
        .await
        .map_err(|err| err.to_string())?
}

fn search_steam_matches_sync(query: String) -> Result<Vec<SteamSearchHit>, String> {
    let clean = NameCandidateGenerator::generate(Some(&query), 1)
        .into_iter()
        .next()
        .map(|candidate| candidate.name)
        .unwrap_or_else(|| query.trim().to_owned());
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        url_encode(&clean)
    );
    let response = UreqTransport
        .get(&url, &[("User-Agent", "RadialLauncher/2.0")])
        .map_err(|error| error.to_string())?;
    if response.status >= 400 {
        return Err(format!("Steam search returned HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    let Some(items) = root.get("items").and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let app_id = item.get("id").and_then(|id| {
                id.as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| id.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            if app_id == "480" || app_id.parse::<u64>().ok().is_none_or(|id| id == 0) {
                return None;
            }
            Some(SteamSearchHit {
                capsule_url: format!(
                    "https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg"
                ),
                app_id,
                name,
            })
        })
        .collect())
}

#[tauri::command]
pub async fn search_media_matches(
    query: String,
    provider: String,
) -> Result<Vec<MediaSearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || search_media_matches_sync(query, provider))
        .await
        .map_err(|err| err.to_string())?
}

fn search_media_matches_sync(
    query: String,
    provider: String,
) -> Result<Vec<MediaSearchHit>, String> {
    let clean = NameCleaner::clean(&query);
    if clean.len() < 2 {
        return Ok(Vec::new());
    }
    match provider.trim().to_ascii_lowercase().as_str() {
        "steam" => search_steam_matches_sync(clean).map(|items| {
            items
                .into_iter()
                .map(|item| MediaSearchHit {
                    id: item.app_id,
                    name: item.name,
                    capsule_url: item.capsule_url,
                })
                .collect()
        }),
        "igdb" => search_igdb_matches(&clean),
        "steamgriddb" | "sgdb" => search_sgdb_matches(&clean),
        _ => Err("Unknown media match provider".to_owned()),
    }
}

fn search_igdb_matches(query: &str) -> Result<Vec<MediaSearchHit>, String> {
    let credentials = load_media_credentials();
    if credentials.igdb_client_id.trim().is_empty()
        || credentials.igdb_client_secret.trim().is_empty()
    {
        return Err("IGDB credentials are not configured".to_owned());
    }

    let escaped = query.replace('"', "\\\"");
    let body = format!("search \"{escaped}\";\nfields name;\nlimit 10;");
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut state = IgdbClientState::default();
    let token = state
        .ensure_token(
            &credentials.igdb_client_id,
            &credentials.igdb_client_secret,
            &clock,
            &transport,
        )
        .map_err(|(_, message)| message)?;
    let delay = |millis: i64| {
        if millis > 0 {
            std::thread::sleep(std::time::Duration::from_millis(millis as u64));
        }
    };
    let response = state
        .post_with_rate_limit(
            "https://api.igdb.com/v4/games",
            &body,
            &credentials.igdb_client_id,
            &token,
            &clock,
            &delay,
            &transport,
        )
        .map_err(|(_, message)| message)?;
    if response.status >= 400 {
        return Err(format!("IGDB search returned HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    Ok(root
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item.get("id").and_then(|value| {
                value
                    .as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| value.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            (!id.is_empty() && !name.trim().is_empty()).then_some(MediaSearchHit {
                id,
                name,
                capsule_url: String::new(),
            })
        })
        .collect())
}

fn search_sgdb_matches(query: &str) -> Result<Vec<MediaSearchHit>, String> {
    let key = load_media_credentials().steam_grid_db_api_key;
    if key.trim().is_empty() {
        return Err("SteamGridDB credentials are not configured".to_owned());
    }
    let url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        url_encode(query)
    );
    let authorization = format!("Bearer {}", key.trim());
    let response = UreqTransport
        .get(&url, &[("Authorization", authorization.as_str())])
        .map_err(|error| error.to_string())?;
    if response.status >= 400 {
        return Err(format!(
            "SteamGridDB search returned HTTP {}",
            response.status
        ));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    let Some(items) = root.get("data").and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(|value| {
                value
                    .as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| value.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            (id.parse::<u64>().is_ok_and(|id| id > 0) && !name.trim().is_empty()).then_some(
                MediaSearchHit {
                    id,
                    name,
                    capsule_url: String::new(),
                },
            )
        })
        .collect())
}

#[tauri::command]
pub async fn resolve_game_media(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_media_for_game(&unique_id, &name, &steam_app_id, false)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn rescan_game_media(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_media_for_game(&unique_id, &name, &steam_app_id, true)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn save_game_override(
    unique_id: String,
    title: String,
    provider: String,
    match_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        save_game_override_sync(unique_id, title, provider, match_id)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn save_game_override_sync(
    unique_id: String,
    title: String,
    provider: String,
    match_id: String,
) -> Result<(), String> {
    if unique_id.trim().is_empty() || title.trim().is_empty() {
        return Err("A game ID and display name are required".to_owned());
    }
    let provider = provider.trim().to_ascii_lowercase();
    let match_id = match_id.trim();
    if !matches!(provider.as_str(), "steam" | "igdb" | "steamgriddb" | "sgdb") {
        return Err("Unknown media match provider".to_owned());
    }
    if match_id.parse::<u64>().map_or(true, |value| value == 0)
        || (provider == "steam" && match_id == "480")
    {
        return Err(match provider.as_str() {
            "steam" => "Steam App ID must be a positive numeric ID other than 480".to_owned(),
            _ => "Media match ID must be a positive numeric ID".to_owned(),
        });
    }
    let path = data_dir().join("overrides.json");
    let mut overrides: HashMap<String, serde_json::Value> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let entry = overrides
        .entry(unique_id.clone())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    if let Some(old_app_id) = entry.as_str().map(str::to_owned) {
        *entry = serde_json::json!({ "AppId": old_app_id });
    }
    let object = entry
        .as_object_mut()
        .ok_or_else(|| "override entry must be an object or legacy app ID".to_owned())?;
    object.insert("DisplayName".to_owned(), serde_json::json!(title.trim()));
    match provider.as_str() {
        "steam" => {
            object.insert("AppId".to_owned(), serde_json::json!(match_id));
            object.remove("IgdbGameId");
            object.remove("SteamGridDbGameId");
        }
        "igdb" => {
            object.insert("IgdbGameId".to_owned(), serde_json::json!(match_id));
        }
        "steamgriddb" | "sgdb" => {
            object.insert("SteamGridDbGameId".to_owned(), serde_json::json!(match_id));
        }
        _ => unreachable!(),
    }
    let json = serde_json::to_string_pretty(&overrides).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(data_dir()).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())?;

    let cache_key = unique_id.trim();
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    resolver.on_rescan_game(cache_key, cache_key);
    Ok(())
}

fn resolve_media_for_game(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    rescan: bool,
) -> Result<serde_json::Value, String> {
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    let cache_key = if unique_id.trim().is_empty() {
        name.trim()
    } else {
        unique_id.trim()
    };
    if rescan {
        resolver.on_rescan_game(unique_id, cache_key);
    }
    let media = resolver.resolve(
        unique_id,
        name,
        (!steam_app_id.trim().is_empty()).then_some(steam_app_id.trim()),
    );
    serde_json::to_value(media).map_err(|error| error.to_string())
}

fn create_media_resolver<'a>(
    clock: &'a SystemClock,
    transport: &'a UreqTransport,
) -> MediaResolver<'a> {
    let settings = LauncherSettings::load(&data_dir());
    let mut credentials = load_media_credentials();
    credentials.media_proxy_url = normalize_proxy_url(&settings.media_proxy_url);
    MediaResolver::load(
        MediaPaths::from_dir(data_dir()),
        credentials,
        clock,
        transport,
        &media_sleep,
    )
}

fn load_media_credentials() -> radial_media::models::MediaCredentials {
    let mut credentials = radial_media::default_credentials();
    let path = data_dir().join("settings.json");
    let Some(object) = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
    else {
        return credentials;
    };

    if let Some(id) = object
        .get("IgdbClientId")
        .and_then(serde_json::Value::as_str)
    {
        if !id.trim().is_empty() {
            credentials.igdb_client_id = id.trim().to_owned();
        }
    }
    if let Some(secret) = object
        .get("IgdbClientSecretEncrypted")
        .and_then(serde_json::Value::as_str)
        .and_then(unprotect_dpapi)
        .or_else(|| {
            object
                .get("IgdbClientSecret")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
    {
        credentials.igdb_client_secret = secret;
    }
    if let Some(key) = object
        .get("SteamGridDbApiKeyEncrypted")
        .and_then(serde_json::Value::as_str)
        .and_then(unprotect_dpapi)
        .or_else(|| {
            object
                .get("SteamGridDbApiKey")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
    {
        credentials.steam_grid_db_api_key = key;
    }
    credentials
}

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "Crypt32")]
extern "system" {
    fn CryptProtectData(
        input: *const DataBlob,
        description: *const u16,
        entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
    fn CryptUnprotectData(
        input: *const DataBlob,
        description: *mut *mut u16,
        entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt: *mut c_void,
        flags: u32,
        output: *mut DataBlob,
    ) -> i32;
}

#[link(name = "Kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

fn protect_dpapi(plain: &str) -> Option<String> {
    let bytes = plain.as_bytes();
    let input = DataBlob {
        cb_data: u32::try_from(bytes.len()).ok()?,
        pb_data: bytes.as_ptr() as *mut u8,
    };
    let description: Vec<u16> = "IGDB_SECRET\0".encode_utf16().collect();
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            description.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        )
    };
    if ok == 0 || output.pb_data.is_null() {
        return None;
    }
    let encrypted =
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    Some(BASE64.encode(&encrypted))
}

fn unprotect_dpapi(encoded: &str) -> Option<String> {
    let mut bytes = BASE64.decode(encoded.trim()).ok()?;
    let input = DataBlob {
        cb_data: u32::try_from(bytes.len()).ok()?,
        pb_data: bytes.as_mut_ptr(),
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            1,
            &mut output,
        )
    };
    bytes.fill(0);
    if ok == 0 || output.pb_data.is_null() {
        return None;
    }
    let plain =
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
    unsafe {
        LocalFree(output.pb_data.cast());
    }
    let text = String::from_utf8(plain).ok();
    text.filter(|value| !value.is_empty())
}

fn media_sleep(millis: i64) {
    if millis > 0 {
        std::thread::sleep(std::time::Duration::from_millis(millis as u64));
    }
}

fn normalize_proxy_url(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() || value.ends_with('/') {
        value.to_owned()
    } else {
        format!("{value}/")
    }
}
