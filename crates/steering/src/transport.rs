//! Relay transport abstraction and the real authenticated client transport.

use radial_network_path::remote::{ClientIdentity, RemoteClient};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

pub trait RelayTransport {
    fn send(&mut self, dest: SocketAddr, payload: &[u8]) -> Result<(), String>;
    fn recv(&mut self, timeout: Duration) -> Result<Option<(SocketAddr, Vec<u8>)>, String>;
    /// Liveness check used for fail-open switching.
    fn probe(&mut self) -> Result<f64, String>;
}

/// Real transport: one authenticated `RemoteClient` session per remote
/// destination (the relay binds one upstream socket per session/destination).
pub struct ClientTransport {
    identity: ClientIdentity,
    server_public: [u8; 32],
    relay_addr: SocketAddr,
    connect_timeout: Duration,
    clients: HashMap<SocketAddr, RemoteClient>,
}

impl ClientTransport {
    pub fn new(
        identity: ClientIdentity,
        server_public: [u8; 32],
        relay_addr: SocketAddr,
        connect_timeout: Duration,
    ) -> Self {
        Self {
            identity,
            server_public,
            relay_addr,
            connect_timeout,
            clients: HashMap::new(),
        }
    }

    fn client_for(&mut self, dest: SocketAddr) -> Result<&mut RemoteClient, String> {
        if !self.clients.contains_key(&dest) {
            let client = RemoteClient::connect(
                self.identity.clone(),
                self.server_public,
                self.relay_addr,
                self.connect_timeout,
            )
            .map_err(|error| format!("relay handshake failed: {error}"))?;
            self.clients.insert(dest, client);
        }
        let client = self.clients.get_mut(&dest).expect("client inserted");
        if client.destination() != Some(dest) {
            client
                .set_destination(dest)
                .map_err(|error| format!("relay destination setup failed: {error}"))?;
        }
        Ok(client)
    }
}

impl RelayTransport for ClientTransport {
    fn send(&mut self, dest: SocketAddr, payload: &[u8]) -> Result<(), String> {
        let client = self.client_for(dest)?;
        client
            .send_data(payload)
            .map_err(|error| format!("relay send failed: {error}"))
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<(SocketAddr, Vec<u8>)>, String> {
        let destinations: Vec<SocketAddr> = self.clients.keys().copied().collect();
        if destinations.is_empty() {
            return Ok(None);
        }
        let slice = timeout
            .checked_div(destinations.len() as u32)
            .unwrap_or(timeout)
            .max(Duration::from_millis(1));
        for dest in destinations {
            let Some(client) = self.clients.get_mut(&dest) else {
                continue;
            };
            match client.recv_data(slice) {
                Ok(Some(payload)) => return Ok(Some((dest, payload))),
                Ok(None) => continue,
                Err(error) => {
                    self.clients.remove(&dest);
                    return Err(format!("relay receive failed: {error}"));
                }
            }
        }
        Ok(None)
    }

    fn probe(&mut self) -> Result<f64, String> {
        let dest = self
            .clients
            .keys()
            .next()
            .copied()
            .unwrap_or(self.relay_addr);
        let client = self.client_for(dest)?;
        client
            .probe(Duration::from_millis(800))
            .map_err(|error| format!("relay probe failed: {error}"))
    }
}
