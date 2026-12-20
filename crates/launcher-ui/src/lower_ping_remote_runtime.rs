//! Gated remote-relay activation probe for Lower the Ping! launches.
//! Activation performs the authenticated handshake and encrypted echo only;
//! it never steers game traffic, installs a driver, or changes routes.
//! Recovery (`stop_remote_activation_sync`) is never feature-gated.

use crate::features::FeaturesConfig;
use crate::lower_ping_remote_store as store;
use radial_network_path::remote::RemoteClient;
use serde_json::{json, Value};
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ACTIVATION_NOTE: &str =
    "Authenticated relay probe session only; no game traffic is steered and no ping reduction is claimed.";

#[derive(Debug, Clone, Default)]
pub(crate) struct RemoteRuntimeState {
    pub active: bool,
    pub last_probe_rtt_ms: Option<f64>,
    pub last_probe_at_unix_ms: Option<u64>,
    pub last_error: Option<String>,
}

static STATE: OnceLock<Mutex<RemoteRuntimeState>> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, RemoteRuntimeState> {
    STATE
        .get_or_init(|| Mutex::new(RemoteRuntimeState::default()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn should_activate_remote(lower_ping_enabled: bool, features: &FeaturesConfig) -> bool {
    lower_ping_enabled && features.network_path_engine && features.lower_ping_remote
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(1)
}

fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    (host, port)
        .to_socket_addrs()
        .map_err(|_| "relay host could not be resolved".to_owned())?
        .next()
        .ok_or_else(|| "relay host resolved to no address".to_owned())
}

pub(crate) fn start_reference_remote_activation_sync() -> Result<Value, String> {
    let dir = crate::launcher_settings::data_dir();
    let (link, identity) = {
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let settings = crate::launcher_settings::LauncherSettings::load(&dir);
        if !should_activate_remote(settings.lower_ping_enabled, &features) {
            return Err("remote activation requires opt-in lower_ping_remote, network_path_engine and LowerPingEnabled".into());
        }
        let (peer, link) = store::stored_peer_in(&dir)?
            .ok_or_else(|| "no relay link has been imported".to_owned())?;
        if !peer.confirmed {
            return Err("relay peer fingerprint has not been confirmed".into());
        }
        let identity = store::load_or_create_client_identity_in(&dir)?;
        (link, identity)
    };
    let relay_host = link.host.clone();
    let relay_port = link.port;
    let address = resolve(&link.host, link.port)?;
    let result = RemoteClient::connect(
        identity,
        link.server_public_key,
        address,
        Duration::from_secs(2),
    )
    .and_then(|mut client| {
        let rtt = client.probe(Duration::from_secs(1));
        client.close();
        rtt
    });
    let mut current = state();
    match result {
        Ok(rtt_ms) => {
            *current = RemoteRuntimeState {
                active: true,
                last_probe_rtt_ms: Some(rtt_ms),
                last_probe_at_unix_ms: Some(now_ms()),
                last_error: None,
            };
            Ok(json!({
                "ok": true,
                "active": true,
                "relayHost": relay_host,
                "relayPort": relay_port,
                "probe_rtt_ms": rtt_ms,
                "note": format!(
                    "{ACTIVATION_NOTE} Authenticated handshake and encrypted echo succeeded; this does not route game traffic or claim lower ping."
                ),
            }))
        }
        Err(error) => {
            let message = error.to_string();
            current.active = false;
            current.last_error = Some("authenticated relay activation failed".to_owned());
            Err(format!("authenticated relay activation failed: {message}"))
        }
    }
}

/// Ungated recovery: marks any remote probe session stopped. Safe to call
/// repeatedly, when features are off, or after a corrupt store.
pub(crate) fn stop_remote_activation_sync() -> Value {
    let mut current = state();
    let was_active = current.active;
    current.active = false;
    current.last_error = None;
    json!({
        "stopped": true,
        "was_active": was_active,
        "active": false,
    })
}

pub(crate) fn status_json() -> Value {
    let current = state().clone();
    json!({
        "active": current.active,
        "last_probe_rtt_ms": current.last_probe_rtt_ms,
        "last_probe_at_unix_ms": current.last_probe_at_unix_ms,
        "last_error": current.last_error,
        "note": ACTIVATION_NOTE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_requires_all_opt_in_gates() {
        let mut features = FeaturesConfig::default();
        assert!(!should_activate_remote(true, &features));
        features.network_path_engine = true;
        assert!(!should_activate_remote(true, &features));
        features.lower_ping_remote = true;
        assert!(should_activate_remote(true, &features));
        assert!(!should_activate_remote(false, &features));
        assert!(
            ACTIVATION_NOTE.contains("no game traffic is steered"),
            "must never claim steering"
        );
        assert!(ACTIVATION_NOTE.contains("no ping reduction is claimed"));
    }

    #[test]
    fn stop_is_ungated_and_reports_recovery() {
        {
            let mut current = state();
            current.active = true;
            current.last_error = Some("previous".into());
        }
        let stopped = stop_remote_activation_sync();
        assert_eq!(stopped["stopped"], true);
        assert_eq!(stopped["was_active"], true);
        assert_eq!(stopped["active"], false);
        assert_eq!(status_json()["active"], false);
        assert!(status_json()["last_error"].is_null());
        // Repeated stop is harmless.
        assert_eq!(stop_remote_activation_sync()["was_active"], false);
    }
}
