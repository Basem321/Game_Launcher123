//! Validated Tauri commands for the experimental Lower the Ping! remote
//! relay path and per-game anti-cheat warning consent. Read-only status and
//! consent status stay ungated; peer setup, handshake tests, measurements
//! and identity creation require the opt-in `lower_ping_remote` feature.
//! No command installs drivers, touches routes, or opens game processes.

use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::lower_ping_consent::{self, GameConsentStatus};
use crate::lower_ping_remote_store as store;
use crate::lower_ping_results;
use radial_network_path::remote::{
    measure_direct_vs_relay, MeasureConfig, RelayLink, RemoteClient,
};
use serde_json::{json, Value};
use std::net::{SocketAddr, ToSocketAddrs};
use std::time::Duration;

const STATUS_NOTE: &str = "Experimental authenticated UDP relay path. Optional Wintun IPv4 UDP steering runs in a separate elevated helper and fails open to direct routing; no kernel driver, WinDivert, or interception is used, and no ping improvement is claimed without owner-run records in lower_ping_results.json.";

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("lower ping remote task failed: {error}"))?
}

fn ensure_remote(features: &FeaturesConfig) -> Result<(), String> {
    if features.lower_ping_remote {
        Ok(())
    } else {
        Err("lower_ping_remote is disabled in features.json; opt in from Advanced -> Lower the Ping!".into())
    }
}

fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    let host = host.trim();
    if host.is_empty()
        || host.len() > 253
        || host.chars().any(|c| c.is_control() || c.is_whitespace())
        || port == 0
    {
        return Err("relay or target host/port is invalid".into());
    }
    (host, port)
        .to_socket_addrs()
        .map_err(|_| "relay or target host could not be resolved".to_owned())?
        .next()
        .ok_or_else(|| "relay or target host resolved to no address".to_owned())
}

fn confirmed_peer(dir: &std::path::Path) -> Result<(RelayLink, store::StoredPeer), String> {
    let (peer, link) =
        store::stored_peer_in(dir)?.ok_or_else(|| "no relay link has been imported".to_owned())?;
    if !peer.confirmed {
        return Err("review and type the relay fingerprint to confirm this peer first".into());
    }
    Ok((link, peer))
}

fn status_sync() -> Result<Value, String> {
    let dir = data_dir();
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let settings = LauncherSettings::load(&dir);
    let file = store::load_remote_from(&dir)?;
    let public = store::client_public_only_in(&dir)?;
    let latest = lower_ping_results::latest_summary_in(&dir)?;
    let peer = file.peer.as_ref().map(|peer| {
        json!({
            "host": peer.host,
            "port": peer.port,
            "publicKey": peer.public_key,
            "fingerprint": peer.fingerprint,
            "confirmed": peer.confirmed,
        })
    });
    Ok(json!({
        "remoteFeatureEnabled": features.lower_ping_remote,
        "lowerPingEnabled": settings.lower_ping_enabled,
        "networkPathEngine": features.network_path_engine,
        "steering": {
            "available": crate::lower_ping_steering::steering_available(),
            "featureEnabled": features.lower_ping_steering,
            "reason": if crate::lower_ping_steering::steering_available() {
                "Wintun helper and signed wintun.dll are bundled; steering is IPv4 UDP only and starts on demand."
            } else {
                "Steering helper or signed wintun.dll is not present next to the launcher."
            },
        },
        "peer": peer,
        "peerReady": file.peer.as_ref().is_some_and(|peer| peer.confirmed),
        "clientPublicKey": public.as_ref().map(|p| p.0.clone()),
        "clientFingerprint": public.as_ref().map(|p| p.1.clone()),
        "results": latest,
        "runtime": crate::lower_ping_remote_runtime::status_json(),
        "note": STATUS_NOTE,
    }))
}

#[tauri::command]
pub async fn lower_ping_remote_status() -> Result<Value, String> {
    blocking(status_sync).await
}

fn mutate_peer(work: impl FnOnce(&std::path::Path) -> Result<(), String>) -> Result<(), String> {
    let dir = data_dir();
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    ensure_remote(&features)?;
    work(&dir)
}

fn import_sync(link: String) -> Result<(), String> {
    mutate_peer(|dir| {
        store::import_link_in(dir, &link)?;
        Ok(())
    })
}

#[tauri::command]
pub async fn lower_ping_remote_import_link(link: String) -> Result<Value, String> {
    blocking(move || {
        import_sync(link)?;
        status_sync()
    })
    .await
}

#[tauri::command]
pub async fn lower_ping_remote_confirm_peer(fingerprint: String) -> Result<Value, String> {
    blocking(move || {
        mutate_peer(|dir| {
            store::confirm_peer_in(dir, &fingerprint)?;
            Ok(())
        })?;
        status_sync()
    })
    .await
}

/// Peer removal stays available without the feature flag so a bad import
/// or disabled opt-in can always be cleaned up.
#[tauri::command]
pub async fn lower_ping_remote_remove_peer() -> Result<Value, String> {
    blocking(|| {
        let dir = data_dir();
        {
            let _guard = crate::settings_tx::lock_settings_transaction()?;
            store::remove_peer_in(&dir)?;
        }
        status_sync()
    })
    .await
}

#[tauri::command]
pub async fn lower_ping_remote_identity() -> Result<Value, String> {
    blocking(|| {
        let dir = data_dir();
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        ensure_remote(&features)?;
        let identity = store::load_or_create_client_identity_in(&dir)?;
        Ok(json!({
            "clientPublicKey": identity.public_key_encoded(),
            "clientFingerprint": radial_network_path::remote::fingerprint(&identity.public_key()),
        }))
    })
    .await
}

fn connect_and_probe() -> Result<(RelayLink, Value), String> {
    let dir = data_dir();
    let (link, identity) = {
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        ensure_remote(&features)?;
        let (link, _peer) = confirmed_peer(&dir)?;
        let identity = store::load_or_create_client_identity_in(&dir)?;
        (link, identity)
    };
    let relay_addr = resolve(&link.host, link.port)?;
    let mut client = RemoteClient::connect(
        identity,
        link.server_public_key,
        relay_addr,
        Duration::from_secs(2),
    )
    .map_err(|error| format!("relay handshake failed: {error}"))?;
    let rtt = client
        .probe(Duration::from_secs(1))
        .map_err(|error| format!("authenticated relay probe failed: {error}"))?;
    client.close();
    Ok((
        link.clone(),
        json!({
            "ok": true,
            "relayHost": link.host,
            "relayPort": link.port,
            "probe_rtt_ms": rtt,
            "note": "Authenticated handshake and encrypted echo succeeded. This does not route game traffic or claim lower ping.",
        }),
    ))
}

#[tauri::command]
pub async fn lower_ping_remote_test_connection() -> Result<Value, String> {
    blocking(|| connect_and_probe().map(|(_, value)| value)).await
}

pub(crate) fn measure_sync(
    target_host: String,
    target_port: u16,
    samples_per_path: Option<usize>,
) -> Result<Value, String> {
    let dir = data_dir();
    let (link, identity) = {
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        ensure_remote(&features)?;
        let (link, _peer) = confirmed_peer(&dir)?;
        let identity = store::load_or_create_client_identity_in(&dir)?;
        (link, identity)
    };
    let relay_addr = resolve(&link.host, link.port)?;
    let target = resolve(&target_host, target_port)?;
    let config = MeasureConfig {
        identity,
        server_public: link.server_public_key,
        relay_addr,
        target,
        samples_per_path: samples_per_path.unwrap_or(100).clamp(100, 1000),
        timeout: Duration::from_millis(300),
        interval: Duration::from_millis(10),
    };
    let report = measure_direct_vs_relay(&config)
        .map_err(|error| format!("direct/relay measurement failed: {error}"))?;
    let target_label = format!("{}:{}", target_host.trim(), target_port);
    let record = lower_ping_results::record_measurement_in(
        &dir,
        "launcher_remote_measure",
        &link.host,
        &target_label,
        &report,
    )?;
    Ok(json!({
        "report": report,
        "record": record,
        "note": "Owner-invoked UDP echo measurement recorded in lower_ping_results.json; no ping improvement is claimed automatically.",
    }))
}

#[tauri::command]
pub async fn lower_ping_remote_measure(
    target_host: String,
    target_port: u16,
    samples_per_path: Option<usize>,
) -> Result<Value, String> {
    blocking(move || measure_sync(target_host, target_port, samples_per_path)).await
}

#[tauri::command]
pub async fn lower_ping_anti_cheat_status(
    unique_id: String,
    exe_path: String,
) -> Result<GameConsentStatus, String> {
    blocking(move || lower_ping_consent::game_status_in(&data_dir(), &unique_id, &exe_path)).await
}

#[tauri::command]
pub async fn lower_ping_set_game_consent(
    unique_id: String,
    exe_path: String,
    allowed: bool,
    acknowledged: bool,
    acknowledged_providers: Vec<String>,
) -> Result<GameConsentStatus, String> {
    blocking(move || {
        let dir = data_dir();
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        lower_ping_consent::set_game_consent_in(
            &dir,
            &unique_id,
            &exe_path,
            allowed,
            acknowledged,
            &acknowledged_providers,
        )
    })
    .await
}

#[cfg(test)]
#[path = "lower_ping_remote_commands_tests.rs"]
mod tests;
