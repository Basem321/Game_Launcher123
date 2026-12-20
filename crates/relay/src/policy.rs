//! Destination CIDR and port filter. Private/local targets are blocked by
//! default and CIDR/port allowlists are always required.

use crate::config::RelayConfig;
use radial_network_path::protocol::Destination;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpNet {
    addr: IpAddr,
    prefix: u8,
}

impl IpNet {
    pub fn parse(text: &str) -> Result<Self, String> {
        let (addr_text, prefix_text) = text
            .split_once('/')
            .ok_or_else(|| format!("CIDR {text:?} is missing a prefix length"))?;
        let addr: IpAddr = addr_text
            .parse()
            .map_err(|_| format!("CIDR {text:?} has an invalid IP address"))?;
        let prefix: u8 = prefix_text
            .parse()
            .map_err(|_| format!("CIDR {text:?} has an invalid prefix length"))?;
        let max = if addr.is_ipv4() { 32 } else { 128 };
        if prefix > max {
            return Err(format!("CIDR {text:?} prefix exceeds {max}"));
        }
        let network = mask_ip(addr, prefix);
        if network != addr {
            return Err(format!("CIDR {text:?} has host bits set"));
        }
        Ok(Self { addr, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip) {
            (IpAddr::V4(net), IpAddr::V4(candidate)) => {
                mask_v4(candidate, self.prefix) == u32::from(net)
            }
            (IpAddr::V6(net), IpAddr::V6(candidate)) => {
                mask_v6(candidate, self.prefix) == u128::from(net)
            }
            _ => false,
        }
    }
}

fn mask_v4(ip: Ipv4Addr, prefix: u8) -> u32 {
    let value = u32::from(ip);
    if prefix == 0 {
        0
    } else {
        value & (u32::MAX << (32 - prefix))
    }
}

fn mask_v6(ip: Ipv6Addr, prefix: u8) -> u128 {
    let value = u128::from(ip);
    if prefix == 0 {
        0
    } else {
        value & (u128::MAX << (128 - prefix))
    }
}

fn mask_ip(ip: IpAddr, prefix: u8) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(Ipv4Addr::from(mask_v4(v4, prefix))),
        IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from(mask_v6(v6, prefix))),
    }
}

#[derive(Debug, Clone)]
pub struct DestinationPolicy {
    allow_private: bool,
    cidrs: Vec<IpNet>,
    ports: Vec<(u16, u16)>,
}

impl DestinationPolicy {
    pub fn from_config(config: &RelayConfig) -> Result<Self, String> {
        let mut cidrs = Vec::with_capacity(config.allowed_cidrs.len());
        for text in &config.allowed_cidrs {
            cidrs.push(IpNet::parse(text)?);
        }
        let mut ports = Vec::with_capacity(config.allowed_ports.len());
        for text in &config.allowed_ports {
            ports.push(parse_port_range(text)?);
        }
        if cidrs.is_empty() || ports.is_empty() {
            return Err("destination allowlists must not be empty".into());
        }
        Ok(Self {
            allow_private: config.allow_private_destinations,
            cidrs,
            ports,
        })
    }

    /// Returns the IP endpoint if allowed. Domain destinations are rejected:
    /// the relay never performs DNS resolution for clients.
    pub fn allow(&self, destination: &Destination) -> Option<SocketAddr> {
        let addr = destination.socket_addr()?;
        if self.allow_socket(addr) {
            Some(addr)
        } else {
            None
        }
    }

    pub fn allow_socket(&self, addr: SocketAddr) -> bool {
        let port = addr.port();
        if port == 0
            || !self
                .ports
                .iter()
                .any(|(lo, hi)| (*lo..=*hi).contains(&port))
        {
            return false;
        }
        if !address_shape_allowed(addr.ip(), self.allow_private) {
            return false;
        }
        self.cidrs.iter().any(|cidr| cidr.contains(addr.ip()))
    }
}

fn parse_port_range(text: &str) -> Result<(u16, u16), String> {
    let (start, end) = match text.split_once('-') {
        Some((a, b)) => (a, b),
        None => (text, text),
    };
    let start: u16 = start
        .parse()
        .map_err(|_| format!("port range {text:?} is invalid"))?;
    let end: u16 = end
        .parse()
        .map_err(|_| format!("port range {text:?} is invalid"))?;
    if start == 0 || end < start {
        return Err(format!("port range {text:?} is empty or includes zero"));
    }
    Ok((start, end))
}

fn mapped_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let segments = ip.segments();
    if segments[..5] == [0, 0, 0, 0, 0] && segments[5] == 0xffff {
        Some(Ipv4Addr::new(
            (segments[6] >> 8) as u8,
            segments[6] as u8,
            (segments[7] >> 8) as u8,
            segments[7] as u8,
        ))
    } else {
        None
    }
}

fn address_shape_allowed(ip: IpAddr, allow_private: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => v4_shape_allowed(v4, allow_private),
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            let unspecified = segments == [0; 8];
            let multicast = (segments[0] & 0xff00) == 0xff00;
            if unspecified || multicast {
                return false;
            }
            if let Some(v4) = mapped_v4(v6) {
                return v4_shape_allowed(v4, allow_private);
            }
            if !allow_private {
                let loopback = segments == [0, 0, 0, 0, 0, 0, 0, 1];
                let unique_local = (segments[0] & 0xfe00) == 0xfc00;
                let link_local = (segments[0] & 0xffc0) == 0xfe80;
                let site_local = (segments[0] & 0xffc0) == 0xfec0;
                let documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
                if loopback || unique_local || link_local || site_local || documentation {
                    return false;
                }
            }
            true
        }
    }
}

fn v4_shape_allowed(ip: Ipv4Addr, allow_private: bool) -> bool {
    let octets = ip.octets();
    let unspecified = octets == [0, 0, 0, 0];
    let multicast = (octets[0] & 0xf0) == 224;
    let broadcast = octets == [255, 255, 255, 255];
    if unspecified || multicast || broadcast {
        return false;
    }
    if allow_private {
        return true;
    }
    let private_or_local = octets[0] == 10
        || (octets[0] == 172 && (16..=31).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 168)
        || octets[0] == 127
        || (octets[0] == 169 && octets[1] == 254)
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
        || octets[0] >= 240;
    !private_or_local
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(allow_private: bool, cidrs: &[&str], ports: &[&str]) -> DestinationPolicy {
        let config = RelayConfig {
            allow_private_destinations: allow_private,
            allowed_cidrs: cidrs.iter().map(|s| (*s).to_string()).collect(),
            allowed_ports: ports.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        };
        DestinationPolicy::from_config(&config).unwrap()
    }

    #[test]
    fn cidr_parsing_rejects_host_bits_and_bad_prefixes() {
        assert!(IpNet::parse("10.0.0.0/8")
            .unwrap()
            .contains("10.9.8.7".parse().unwrap()));
        assert!(!IpNet::parse("10.0.0.0/8")
            .unwrap()
            .contains("11.0.0.1".parse().unwrap()));
        assert!(IpNet::parse("2001:db8::/32").is_ok());
        assert!(IpNet::parse("10.0.0.1/8").is_err());
        assert!(IpNet::parse("10.0.0.0/33").is_err());
        assert!(IpNet::parse("10.0.0.0").is_err());
    }

    #[test]
    fn private_loopback_and_metadata_are_blocked_by_default() {
        let default_policy = policy(false, &["0.0.0.0/0", "::/0"], &["1-65535"]);
        for denied in [
            "127.0.0.1:27015",
            "10.1.2.3:27015",
            "172.16.0.1:27015",
            "192.168.1.10:27015",
            "169.254.169.254:80",
            "100.64.0.1:27015",
            "[::1]:27015",
            "[fe80::1]:27015",
            "[fc00::1]:27015",
            "[::ffff:127.0.0.1]:27015",
            "224.0.0.1:27015",
            "0.0.0.0:27015",
        ] {
            assert!(
                !default_policy.allow_socket(denied.parse().unwrap()),
                "{denied}"
            );
        }
        assert!(default_policy.allow_socket("198.41.0.4:27015".parse().unwrap()));
        assert!(default_policy.allow_socket("[2606:4700:4700::1111]:27015".parse().unwrap()));
        let domain = Destination::Domain("example.com".into(), 27015);
        assert!(default_policy.allow(&domain).is_none());
    }

    #[test]
    fn explicit_cidr_ports_and_private_override_are_enforced() {
        let narrow = policy(false, &["45.33.0.0/16"], &["27015-27050"]);
        assert!(narrow.allow_socket("45.33.32.7:27015".parse().unwrap()));
        assert!(!narrow.allow_socket("45.33.32.7:27051".parse().unwrap()));
        assert!(!narrow.allow_socket("45.34.32.7:27015".parse().unwrap()));
        let local = policy(true, &["127.0.0.0/8"], &["27015"]);
        assert!(local.allow_socket("127.0.0.1:27015".parse().unwrap()));
        assert!(!local.allow_socket("127.0.0.1:0".parse().unwrap()));
        assert!(!local.allow_socket("224.0.0.1:27015".parse().unwrap()));
    }
}
