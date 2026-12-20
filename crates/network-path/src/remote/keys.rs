//! Relay public-key encoding, `radial-relay://` links, and pinned fingerprints.

use crate::error::{EngineError, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

pub const LINK_SCHEME: &str = "radial-relay://";
pub const MAX_HOST_CHARS: usize = 253;
pub const MAX_KEY_CHARS: usize = 64;

pub fn encode_key(key: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(key)
}

pub fn decode_key(text: &str) -> Result<[u8; 32]> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(EngineError::invalid("public key encoding is invalid"));
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(trimmed)
        .map_err(|_| EngineError::invalid("public key is not valid base64url"))?;
    if bytes.len() != 32 {
        return Err(EngineError::invalid("public key must be exactly 32 bytes"));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Ok(key)
}

/// Full lowercase SHA-256 hex of the 32-byte public key. Users pin this
/// fingerprint; it changes if a server key is rotated.
pub fn fingerprint(public_key: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayLink {
    pub host: String,
    pub port: u16,
    pub server_public_key: [u8; 32],
}

impl RelayLink {
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.server_public_key)
    }

    pub fn socket_addr(&self) -> Option<SocketAddr> {
        let ip: IpAddr = self.host.parse().ok()?;
        Some(SocketAddr::new(ip, self.port))
    }

    pub fn to_uri(&self) -> String {
        let host = if self.host.parse::<Ipv6Addr>().is_ok() {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!(
            "{}{}@{}:{}",
            LINK_SCHEME,
            encode_key(&self.server_public_key),
            host,
            self.port
        )
    }

    pub fn parse(uri: &str) -> Result<Self> {
        let trimmed = uri.trim();
        let rest = trimmed
            .strip_prefix(LINK_SCHEME)
            .ok_or_else(|| EngineError::invalid("relay link must start with radial-relay://"))?;
        if rest.len() > MAX_KEY_CHARS + MAX_HOST_CHARS + 16 || rest.contains(['/', '?', '#']) {
            return Err(EngineError::invalid(
                "relay link contains unsupported path, query, fragment, or excessive length",
            ));
        }
        let (key_part, authority) = rest
            .split_once('@')
            .ok_or_else(|| EngineError::invalid("relay link is missing @host"))?;
        if key_part.len() > MAX_KEY_CHARS {
            return Err(EngineError::invalid("relay link public key is too long"));
        }
        let server_public_key = decode_key(key_part)?;
        let (host, port_text): (String, &str) = if let Some(bracketed) = authority.strip_prefix('[')
        {
            let (host, remainder) = bracketed
                .split_once(']')
                .ok_or_else(|| EngineError::invalid("relay link has an invalid IPv6 host"))?;
            let port = remainder
                .strip_prefix(':')
                .ok_or_else(|| EngineError::invalid("relay link is missing a port"))?;
            (host.to_owned(), port)
        } else {
            let (host, port) = authority
                .rsplit_once(':')
                .ok_or_else(|| EngineError::invalid("relay link is missing a port"))?;
            (host.to_owned(), port)
        };
        let host = host.trim().to_ascii_lowercase();
        valid_host(&host)?;
        let port: u16 = port_text
            .parse()
            .map_err(|_| EngineError::invalid("relay link port is not a valid u16"))?;
        if port == 0 {
            return Err(EngineError::invalid("relay link port cannot be zero"));
        }
        if let Ok(ip) = host.parse::<IpAddr>() {
            if ip.is_unspecified() || ip.is_multicast() || ip == IpAddr::V4(Ipv4Addr::BROADCAST) {
                return Err(EngineError::invalid(
                    "relay link must not target an unspecified, multicast, or broadcast host",
                ));
            }
        }
        Ok(Self {
            host,
            port,
            server_public_key,
        })
    }
}

fn valid_host(host: &str) -> Result<()> {
    if host.is_empty() || host.len() > MAX_HOST_CHARS {
        return Err(EngineError::invalid("relay host length is invalid"));
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return Err(EngineError::invalid("relay hostname labels are invalid"));
    }
    let valid_char = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == ':';
    if !host.chars().all(valid_char) {
        return Err(EngineError::invalid(
            "relay host must be a DNS name, IPv4, or bracketed IPv6 literal",
        ));
    }
    if !host.contains(':') {
        for label in host.split('.') {
            if label.is_empty() || label.len() > 63 || label.starts_with('-') {
                return Err(EngineError::invalid("relay hostname label is invalid"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_round_trips_dns_ipv4_and_ipv6_and_rejects_bad_input() {
        let key = [7u8; 32];
        for host in ["relay.example.com", "203.0.113.5", "2001:db8::5"] {
            let link = RelayLink {
                host: host.into(),
                port: 41820,
                server_public_key: key,
            };
            let uri = link.to_uri();
            let parsed = RelayLink::parse(&uri).unwrap();
            assert_eq!(parsed, link);
            assert_eq!(parsed.fingerprint().len(), 64);
        }
        for bad in [
            "http://relay.example.com",
            "radial-relay://bad@host:1",
            "radial-relay://AAAA@host:0",
            "radial-relay://AAAA@host",
            "radial-relay://AAAA@[::1]:41820/path",
            "radial-relay://AAAA@-bad.example:1",
        ] {
            assert!(RelayLink::parse(bad).is_err(), "accepted {bad}");
        }
        let uri = format!("radial-relay://{}@127.0.0.1:41820", encode_key(&key));
        assert!(RelayLink::parse(&uri).is_ok());
        assert!(RelayLink::parse(&uri.replace("127.0.0.1", "0.0.0.0")).is_err());
        let mut wrong = key;
        wrong[0] ^= 1;
        assert_ne!(fingerprint(&key), fingerprint(&wrong));
    }
}
