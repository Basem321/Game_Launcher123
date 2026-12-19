//! Bounded destination metadata used by SessionSetup and RFC 1928 SOCKS5.

use crate::error::{EngineError, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    V4([u8; 4], u16),
    V6([u8; 16], u16),
    Domain(String, u16),
}

impl Destination {
    pub fn from_socket(value: SocketAddr) -> Self {
        match value {
            SocketAddr::V4(addr) => Self::V4(addr.ip().octets(), addr.port()),
            SocketAddr::V6(addr) => Self::V6(addr.ip().octets(), addr.port()),
        }
    }

    pub fn socket_addr(&self) -> Option<SocketAddr> {
        match self {
            Self::V4(octets, port) => Some(SocketAddr::new(
                IpAddr::from(Ipv4Addr::from(*octets)),
                *port,
            )),
            Self::V6(octets, port) => Some(SocketAddr::new(
                IpAddr::from(Ipv6Addr::from(*octets)),
                *port,
            )),
            Self::Domain(_, _) => None,
        }
    }

    pub fn port(&self) -> u16 {
        match self {
            Self::V4(_, port) | Self::V6(_, port) | Self::Domain(_, port) => *port,
        }
    }

    /// Metadata/SessionSetup form: `[atyp, addr_len, addr, port_be]`.
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.check_port()?;
        let mut out = Vec::new();
        match self {
            Self::V4(octets, port) => {
                out.extend([1, 4]);
                out.extend(octets);
                out.extend(port.to_be_bytes());
            }
            Self::V6(octets, port) => {
                out.extend([4, 16]);
                out.extend(octets);
                out.extend(port.to_be_bytes());
            }
            Self::Domain(domain, port) => {
                validate_domain(domain)?;
                out.extend([3, domain.len() as u8]);
                out.extend(domain.as_bytes());
                out.extend(port.to_be_bytes());
            }
        }
        Ok(out)
    }

    /// RFC 1928 SOCKS5 address form: `[atyp, addr, port_be]`; only domains
    /// carry a one-byte length after ATYP.
    pub fn encode_socks5(&self) -> Result<Vec<u8>> {
        self.check_port()?;
        let mut out = Vec::new();
        match self {
            Self::V4(octets, port) => {
                out.push(1);
                out.extend(octets);
                out.extend(port.to_be_bytes());
            }
            Self::V6(octets, port) => {
                out.push(4);
                out.extend(octets);
                out.extend(port.to_be_bytes());
            }
            Self::Domain(domain, port) => {
                validate_domain(domain)?;
                out.extend([3, domain.len() as u8]);
                out.extend(domain.as_bytes());
                out.extend(port.to_be_bytes());
            }
        }
        Ok(out)
    }

    pub fn decode(input: &[u8]) -> Result<(Self, usize)> {
        let (destination, used) = Self::decode_prefix(input)?;
        if used != input.len() {
            return Err(EngineError::new(
                "InvalidDestination",
                "trailing bytes after destination",
            ));
        }
        Ok((destination, used))
    }

    pub fn decode_prefix(input: &[u8]) -> Result<(Self, usize)> {
        if input.len() < 4 {
            return Err(EngineError::new(
                "InvalidDestination",
                "truncated destination",
            ));
        }
        let len = input[1] as usize;
        if input.len() < len + 4 {
            return Err(EngineError::new(
                "InvalidDestination",
                "destination length mismatch",
            ));
        }
        let port = u16::from_be_bytes([input[len + 2], input[len + 3]]);
        if port == 0 {
            return Err(EngineError::new(
                "InvalidDestination",
                "destination port cannot be zero",
            ));
        }
        let destination = match input[0] {
            1 if len == 4 => Self::V4(input[2..6].try_into().unwrap(), port),
            4 if len == 16 => Self::V6(input[2..18].try_into().unwrap(), port),
            3 if (1..=255).contains(&len) => {
                let domain = std::str::from_utf8(&input[2..len + 2])
                    .map_err(|_| EngineError::new("InvalidDestination", "domain is not UTF-8"))?;
                validate_domain(domain)?;
                Self::Domain(domain.into(), port)
            }
            _ => {
                return Err(EngineError::new(
                    "InvalidDestination",
                    "address type and length do not agree",
                ))
            }
        };
        Ok((destination, len + 4))
    }

    pub fn decode_socks5_prefix(input: &[u8]) -> Result<(Self, usize)> {
        if input.is_empty() {
            return Err(truncated());
        }
        match input[0] {
            1 => {
                if input.len() < 7 {
                    return Err(truncated());
                }
                let port = u16::from_be_bytes([input[5], input[6]]);
                Self::V4(input[1..5].try_into().unwrap(), port).check_port_used()
            }
            4 => {
                if input.len() < 19 {
                    return Err(truncated());
                }
                let port = u16::from_be_bytes([input[17], input[18]]);
                Self::V6(input[1..17].try_into().unwrap(), port).check_port_used()
            }
            3 => {
                if input.len() < 2 {
                    return Err(truncated());
                }
                let len = input[1] as usize;
                if len == 0 || input.len() < 4 + len {
                    return Err(truncated());
                }
                let domain = std::str::from_utf8(&input[2..2 + len])
                    .map_err(|_| EngineError::new("InvalidDestination", "domain is not UTF-8"))?;
                validate_domain(domain)?;
                let port = u16::from_be_bytes([input[2 + len], input[3 + len]]);
                Self::Domain(domain.into(), port).check_port_used()
            }
            _ => Err(EngineError::new(
                "InvalidDestination",
                "unknown SOCKS5 address type",
            )),
        }
    }

    fn check_port(&self) -> Result<()> {
        if self.port() == 0 {
            return Err(EngineError::new(
                "InvalidDestination",
                "destination port cannot be zero",
            ));
        }
        Ok(())
    }

    fn check_port_used(self) -> Result<(Self, usize)> {
        self.check_port()?;
        let used = match &self {
            Self::V4(..) => 7,
            Self::V6(..) => 19,
            Self::Domain(domain, _) => 4 + domain.len(),
        };
        Ok((self, used))
    }
}

fn validate_domain(domain: &str) -> Result<()> {
    if domain.is_empty()
        || domain.len() > 255
        || !domain.is_ascii()
        || domain
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err(EngineError::invalid(
            "domain destination must be 1-255 printable ASCII bytes",
        ));
    }
    Ok(())
}

fn truncated() -> EngineError {
    EngineError::new(
        "InvalidDestination",
        "truncated or malformed SOCKS5 destination",
    )
}
