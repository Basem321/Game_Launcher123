//! RFC 1928 UDP ASSOCIATE client with optional RFC 1929 authentication.

use crate::config::MAX_DATAGRAM;
use crate::error::{EngineError, Result};
use crate::protocol::Destination;
use std::io::{Read, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket,
};
use std::time::Duration;

#[derive(Debug)]
pub struct Socks5UdpAssociation {
    control: TcpStream,
    udp: UdpSocket,
    relay: SocketAddr,
}

impl Socks5UdpAssociation {
    pub fn connect(
        proxy: SocketAddr,
        authentication: Option<(&str, &str)>,
        timeout: Duration,
    ) -> Result<Self> {
        if proxy.port() == 0 || timeout.is_zero() || timeout > Duration::from_secs(10) {
            return Err(EngineError::invalid("SOCKS proxy and timeout are invalid"));
        }
        let mut control = TcpStream::connect_timeout(&proxy, timeout)
            .map_err(|error| EngineError::io("connect SOCKS5 control", &error))?;
        control
            .set_read_timeout(Some(timeout))
            .map_err(|error| EngineError::io("set SOCKS read timeout", &error))?;
        control
            .set_write_timeout(Some(timeout))
            .map_err(|error| EngineError::io("set SOCKS write timeout", &error))?;
        negotiate(&mut control, authentication)?;
        let bind_ip = if proxy.is_ipv4() {
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        } else {
            IpAddr::V6(Ipv6Addr::UNSPECIFIED)
        };
        let udp = UdpSocket::bind(SocketAddr::new(bind_ip, 0))
            .map_err(|error| EngineError::io("bind SOCKS UDP socket", &error))?;
        udp.set_read_timeout(Some(timeout))
            .map_err(|error| EngineError::io("set SOCKS UDP timeout", &error))?;
        control
            .write_all(&[5, 3, 0, 1, 0, 0, 0, 0, 0, 0])
            .map_err(|error| EngineError::io("request UDP ASSOCIATE", &error))?;
        let mut reply = [0u8; 4];
        control
            .read_exact(&mut reply)
            .map_err(|error| EngineError::io("read UDP ASSOCIATE reply", &error))?;
        if reply[0] != 5 || reply[1] != 0 || reply[2] != 0 {
            return Err(EngineError::new(
                "Socks5Rejected",
                format!("UDP ASSOCIATE failed with reply {}", reply[1]),
            ));
        }
        let destination = read_destination(&mut control, reply[3])?;
        let mut relay = resolve_destination(&destination)?;
        if relay.ip().is_unspecified() {
            relay.set_ip(proxy.ip());
        }
        if relay.port() == 0 {
            return Err(EngineError::new(
                "Socks5Rejected",
                "SOCKS server returned a zero UDP relay port",
            ));
        }
        Ok(Self {
            control,
            udp,
            relay,
        })
    }

    pub fn relay_addr(&self) -> SocketAddr {
        self.relay
    }

    pub fn send_to(&self, destination: &Destination, payload: &[u8]) -> Result<usize> {
        if payload.len() > MAX_DATAGRAM {
            return Err(EngineError::new(
                "InvalidLength",
                "SOCKS UDP payload is too large",
            ));
        }
        let mut packet = vec![0, 0, 0];
        packet.extend(destination.encode_socks5()?);
        packet.extend(payload);
        match self.udp.send_to(&packet, self.relay) {
            Ok(sent) => Ok(sent),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Err(EngineError::new(
                "WouldBlock",
                "SOCKS5 UDP socket would block",
            )),
            Err(error) => Err(EngineError::io("send SOCKS UDP datagram", &error)),
        }
    }

    pub fn recv_from(&self) -> Result<(Destination, Vec<u8>)> {
        self.try_recv_from()?
            .ok_or_else(|| EngineError::new("WouldBlock", "no SOCKS UDP datagram is ready"))
    }

    pub fn try_recv_from(&self) -> Result<Option<(Destination, Vec<u8>)>> {
        let mut packet = vec![0u8; MAX_DATAGRAM + 300];
        let (length, source) = match self.udp.recv_from(&mut packet) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
            Err(error) => return Err(EngineError::io("receive SOCKS UDP datagram", &error)),
        };
        if source != self.relay
            || length < 9
            || packet[0] != 0
            || packet[1] != 0
            || packet[2] != 0
            || length > packet.len()
        {
            return Err(EngineError::new(
                "InvalidSocksPacket",
                "unexpected SOCKS UDP source, reserved bytes, fragmentation, or length",
            ));
        }
        let (destination, used) = Destination::decode_socks5_prefix(&packet[3..length])?;
        if used + 3 >= length {
            return Err(EngineError::new(
                "InvalidSocksPacket",
                "SOCKS UDP datagram has no payload",
            ));
        }
        Ok(Some((destination, packet[3 + used..length].to_vec())))
    }

    pub fn set_nonblocking(&self, enabled: bool) -> Result<()> {
        self.udp
            .set_nonblocking(enabled)
            .map_err(|error| EngineError::io("configure SOCKS UDP socket", &error))
    }

    pub fn close(self) {
        let _ = self.control.shutdown(Shutdown::Both);
    }
}

fn negotiate(control: &mut TcpStream, authentication: Option<(&str, &str)>) -> Result<()> {
    let methods: &[u8] = if authentication.is_some() {
        &[0, 2]
    } else {
        &[0]
    };
    control
        .write_all(&[5, methods.len() as u8])
        .and_then(|_| control.write_all(methods))
        .map_err(|error| EngineError::io("write SOCKS5 negotiation", &error))?;
    let mut response = [0u8; 2];
    control
        .read_exact(&mut response)
        .map_err(|error| EngineError::io("read SOCKS5 negotiation", &error))?;
    if response[0] != 5 || response[1] == 0xff {
        return Err(EngineError::new(
            "Socks5Rejected",
            "SOCKS5 method negotiation failed",
        ));
    }
    match (response[1], authentication) {
        (0, _) => Ok(()),
        (2, Some((username, password))) => authenticate(control, username, password),
        _ => Err(EngineError::new(
            "Socks5Rejected",
            "SOCKS5 authentication method is not configured",
        )),
    }
}

fn authenticate(control: &mut TcpStream, username: &str, password: &str) -> Result<()> {
    if username.is_empty()
        || username.len() > 255
        || password.len() > 255
        || !username.is_ascii()
        || !password.is_ascii()
    {
        return Err(EngineError::invalid(
            "SOCKS credentials must be ASCII with 1-255 username and 0-255 password bytes",
        ));
    }
    let mut request = vec![1, username.len() as u8];
    request.extend(username.as_bytes());
    request.push(password.len() as u8);
    request.extend(password.as_bytes());
    control
        .write_all(&request)
        .map_err(|error| EngineError::io("write SOCKS5 authentication", &error))?;
    let mut response = [0u8; 2];
    control
        .read_exact(&mut response)
        .map_err(|error| EngineError::io("read SOCKS5 authentication", &error))?;
    if response != [1, 0] {
        return Err(EngineError::new(
            "Socks5AuthenticationFailed",
            "SOCKS5 credentials were rejected",
        ));
    }
    Ok(())
}

fn read_destination(control: &mut TcpStream, atyp: u8) -> Result<Destination> {
    let length = match atyp {
        1 => 4,
        4 => 16,
        3 => {
            let mut byte = [0];
            control
                .read_exact(&mut byte)
                .map_err(|error| EngineError::io("read SOCKS domain length", &error))?;
            byte[0] as usize
        }
        _ => {
            return Err(EngineError::new(
                "InvalidSocksPacket",
                "unknown SOCKS address type",
            ))
        }
    };
    let mut bytes = vec![atyp, length as u8];
    let mut body = vec![0u8; length + 2];
    control
        .read_exact(&mut body)
        .map_err(|error| EngineError::io("read SOCKS destination", &error))?;
    bytes.extend(body);
    Destination::decode(&bytes).map(|(destination, _)| destination)
}

fn resolve_destination(destination: &Destination) -> Result<SocketAddr> {
    if let Some(address) = destination.socket_addr() {
        return Ok(address);
    }
    let Destination::Domain(domain, port) = destination else {
        unreachable!()
    };
    (domain.as_str(), *port)
        .to_socket_addrs()
        .map_err(|error| EngineError::io("resolve SOCKS relay domain", &error))?
        .next()
        .ok_or_else(|| {
            EngineError::new(
                "Socks5Rejected",
                "SOCKS relay domain resolved to no addresses",
            )
        })
}
