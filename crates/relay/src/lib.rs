//! Relay configuration, destination policy, and file loading.
//! No secret material is ever logged or included in errors.

pub mod config;
pub mod files;
pub mod policy;
pub mod rate;
pub mod server;

pub use config::{AuthorizedClients, ClientEntry, RelayConfig};
pub use policy::DestinationPolicy;
pub use server::{RelayServer, RelayStats, RunningRelay};

pub const RELAY_CONFIG_FILE: &str = "relay.toml";
pub const RELAY_KEY_FILE: &str = "relay_key.txt";
pub const RELAY_PREVIOUS_KEY_FILE: &str = "relay_key.previous.txt";
pub const CLIENTS_FILE: &str = "authorized_clients.toml";
