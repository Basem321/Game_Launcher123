//! Bounded, validated relay.toml and authorized_clients.toml schemas.

use radial_network_path::remote::decode_key;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::SocketAddr;

pub const DEFAULT_LISTEN: &str = "0.0.0.0:41820";
pub const DEFAULT_PORT: u16 = 41820;

fn default_listen() -> String {
    DEFAULT_LISTEN.into()
}

fn default_host() -> String {
    String::new()
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn default_max_sessions() -> usize {
    64
}

fn default_max_sessions_per_client() -> usize {
    2
}

fn default_client_pps() -> u32 {
    256
}

fn default_handshake_rps() -> u32 {
    4
}

fn default_session_idle() -> u64 {
    120
}

fn default_max_payload() -> usize {
    1200
}

fn default_allowed_cidrs() -> Vec<String> {
    vec!["0.0.0.0/0".into(), "::/0".into()]
}

fn default_allowed_ports() -> Vec<String> {
    vec!["1-65535".into()]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RelayConfig {
    pub listen: String,
    pub public_host: String,
    pub public_port: u16,
    pub max_sessions: usize,
    pub max_sessions_per_client: usize,
    pub client_packets_per_second: u32,
    pub handshake_requests_per_second: u32,
    pub session_idle_seconds: u64,
    pub max_payload: usize,
    pub allow_private_destinations: bool,
    pub allowed_cidrs: Vec<String>,
    pub allowed_ports: Vec<String>,
}

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            listen: default_listen(),
            public_host: default_host(),
            public_port: default_port(),
            max_sessions: default_max_sessions(),
            max_sessions_per_client: default_max_sessions_per_client(),
            client_packets_per_second: default_client_pps(),
            handshake_requests_per_second: default_handshake_rps(),
            session_idle_seconds: default_session_idle(),
            max_payload: default_max_payload(),
            allow_private_destinations: false,
            allowed_cidrs: default_allowed_cidrs(),
            allowed_ports: default_allowed_ports(),
        }
    }
}

impl RelayConfig {
    pub fn validate(&self) -> Result<(), String> {
        let listen = self.listen_addr()?;
        if listen.port() == 0 {
            return Err("listen port cannot be zero".into());
        }
        if self.public_port == 0 {
            return Err("public_port cannot be zero".into());
        }
        if !self.public_host.is_empty() {
            crate::files::link_for(self, &[0u8; 32])
                .map_err(|_| "public_host is not a valid relay host".to_owned())?;
        }
        let valid = (1..=1024).contains(&self.max_sessions)
            && (1..=8).contains(&self.max_sessions_per_client)
            && self.max_sessions_per_client <= self.max_sessions
            && (1..=10_000).contains(&self.client_packets_per_second)
            && (1..=100).contains(&self.handshake_requests_per_second)
            && (10..=3600).contains(&self.session_idle_seconds)
            && (64..=1400).contains(&self.max_payload)
            && (1..=64).contains(&self.allowed_cidrs.len())
            && (1..=64).contains(&self.allowed_ports.len());
        if !valid {
            return Err(
                "relay limits, payload bounds, CIDRs, or ports are outside allowed ranges".into(),
            );
        }
        crate::policy::DestinationPolicy::from_config(self)?;
        Ok(())
    }

    pub fn listen_addr(&self) -> Result<SocketAddr, String> {
        self.listen
            .parse::<SocketAddr>()
            .map_err(|_| "listen must be an IPv4/IPv6 socket address".to_owned())
    }

    pub fn to_toml(&self) -> Result<String, String> {
        self.validate()?;
        toml::to_string_pretty(self)
            .map_err(|error| format!("could not encode relay.toml: {error}"))
    }

    pub fn from_toml(input: &str) -> Result<Self, String> {
        if input.len() > 256 * 1024 {
            return Err("relay configuration exceeds 256 KiB".into());
        }
        let config: Self =
            toml::from_str(input).map_err(|error| format!("relay.toml is invalid: {error}"))?;
        config.validate()?;
        Ok(config)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientEntry {
    pub name: String,
    pub public_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizedClients {
    #[serde(default)]
    pub clients: Vec<ClientEntry>,
}

impl AuthorizedClients {
    pub fn from_toml(input: &str) -> Result<Self, String> {
        if input.len() > 512 * 1024 {
            return Err("authorized_clients.toml exceeds 512 KiB".into());
        }
        let parsed: Self = toml::from_str(input)
            .map_err(|error| format!("authorized_clients.toml is invalid: {error}"))?;
        parsed.validate()?;
        Ok(parsed)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.clients.len() > 1024 {
            return Err("authorized_clients.toml has too many clients".into());
        }
        let mut names = HashSet::new();
        let mut keys = HashSet::new();
        for client in &self.clients {
            if client.name.is_empty()
                || client.name.len() > 64
                || !client
                    .name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            {
                return Err("client names must be 1-64 ASCII letters, digits, '-' or '_'".into());
            }
            let key = decode_key(&client.public_key)
                .map_err(|_| format!("client {} has an invalid public key", client.name))?;
            if !names.insert(client.name.clone()) || !keys.insert(key) {
                return Err("client names and public keys must be unique".into());
            }
        }
        Ok(())
    }

    pub fn add(&mut self, name: &str, public_key: &str) -> Result<(), String> {
        let entry = ClientEntry {
            name: name.into(),
            public_key: public_key.into(),
        };
        let mut candidate = self.clone();
        candidate.clients.push(entry);
        candidate
            .validate()
            .map_err(|error| format!("client was not added: {error}"))?;
        *self = candidate;
        Ok(())
    }

    /// Validated map of raw 32-byte client keys to display names.
    pub fn lookup_map(&self) -> Result<std::collections::HashMap<[u8; 32], String>, String> {
        self.validate()?;
        Ok(self
            .clients
            .iter()
            .map(|client| {
                (
                    decode_key(&client.public_key).expect("validated key"),
                    client.name.clone(),
                )
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use radial_network_path::remote::encode_key;

    #[test]
    fn defaults_round_trip_and_reject_unsafe_limits() {
        let config = RelayConfig::default();
        let text = config.to_toml().unwrap();
        assert_eq!(RelayConfig::from_toml(&text).unwrap(), config);
        let mut bad = config.clone();
        bad.max_payload = 64;
        assert!(bad.validate().is_ok());
        bad.max_payload = 32;
        assert!(bad.validate().is_err());
        bad = config.clone();
        bad.allowed_cidrs = vec!["127.0.0.1/8".into()];
        assert!(bad.validate().is_err());
        bad = config.clone();
        bad.allowed_ports = vec!["0-10".into()];
        assert!(bad.validate().is_err());
    }

    #[test]
    fn authorized_clients_validate_unique_names_and_keys() {
        let key = encode_key(&[7u8; 32]);
        let text = format!("[[clients]]\nname = \"owner-pc\"\npublic_key = \"{key}\"\n");
        let mut clients = AuthorizedClients::from_toml(&text).unwrap();
        assert!(clients.add("second", &key).is_err());
        assert!(clients.add("second", &encode_key(&[8u8; 32])).is_ok());
        assert!(AuthorizedClients::from_toml(
            "clients = [{ name = \"bad/name\", public_key = \"x\" }]"
        )
        .is_err());
        assert!(clients.lookup_map().unwrap().contains_key(&[7u8; 32]));
    }
}
