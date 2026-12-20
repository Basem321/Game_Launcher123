//! Minimal IPv4 + UDP packet parsing and construction for the steering path.

use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdpDatagram {
    pub src: Ipv4Addr,
    pub dst: Ipv4Addr,
    pub src_port: u16,
    pub dst_port: u16,
    pub payload: Vec<u8>,
}

/// Parses an unfragmented IPv4 UDP datagram. Returns `None` for IPv6, TCP,
/// fragmented or malformed packets (those stay outside the steering scope).
pub fn parse_udp_v4(packet: &[u8]) -> Option<UdpDatagram> {
    if packet.len() < 28 || packet[0] >> 4 != 4 {
        return None;
    }
    let ihl = usize::from(packet[0] & 0x0f) * 4;
    if ihl < 20 || packet.len() < ihl + 8 {
        return None;
    }
    let total_len = usize::from(u16::from_be_bytes([packet[2], packet[3]]));
    if total_len < ihl + 8 || total_len > packet.len() {
        return None;
    }
    if packet[9] != 17 {
        return None;
    }
    let frag = u16::from_be_bytes([packet[6], packet[7]]);
    if frag & 0x3fff != 0 {
        return None;
    }
    let src = Ipv4Addr::new(packet[12], packet[13], packet[14], packet[15]);
    let dst = Ipv4Addr::new(packet[16], packet[17], packet[18], packet[19]);
    let udp = &packet[ihl..total_len];
    let src_port = u16::from_be_bytes([udp[0], udp[1]]);
    let dst_port = u16::from_be_bytes([udp[2], udp[3]]);
    let udp_len = usize::from(u16::from_be_bytes([udp[4], udp[5]]));
    if udp_len < 8 || udp_len > udp.len() || src_port == 0 || dst_port == 0 {
        return None;
    }
    Some(UdpDatagram {
        src,
        dst,
        src_port,
        dst_port,
        payload: udp[8..udp_len].to_vec(),
    })
}

/// Builds an unfragmented IPv4 UDP datagram with valid header and UDP checksums.
pub fn build_udp_v4(
    src: Ipv4Addr,
    src_port: u16,
    dst: Ipv4Addr,
    dst_port: u16,
    payload: &[u8],
) -> Option<Vec<u8>> {
    let udp_len = 8usize.checked_add(payload.len())?;
    let total_len = 20usize.checked_add(udp_len)?;
    if udp_len > u16::MAX as usize || total_len > u16::MAX as usize {
        return None;
    }
    let mut packet = vec![0u8; total_len];
    packet[0] = 0x45;
    packet[2..4].copy_from_slice(&(total_len as u16).to_be_bytes());
    packet[6..8].copy_from_slice(&0x4000u16.to_be_bytes()); // DF
    packet[8] = 64;
    packet[9] = 17;
    packet[12..16].copy_from_slice(&src.octets());
    packet[16..20].copy_from_slice(&dst.octets());
    let ip_sum = checksum(&packet[..20]);
    packet[10..12].copy_from_slice(&ip_sum.to_be_bytes());
    packet[20..22].copy_from_slice(&src_port.to_be_bytes());
    packet[22..24].copy_from_slice(&dst_port.to_be_bytes());
    packet[24..26].copy_from_slice(&(udp_len as u16).to_be_bytes());
    packet[28..].copy_from_slice(payload);
    let mut pseudo = Vec::with_capacity(12 + udp_len);
    pseudo.extend_from_slice(&src.octets());
    pseudo.extend_from_slice(&dst.octets());
    pseudo.push(0);
    pseudo.push(17);
    pseudo.extend_from_slice(&(udp_len as u16).to_be_bytes());
    pseudo.extend_from_slice(&packet[20..]);
    let mut udp_sum = checksum(&pseudo);
    if udp_sum == 0 {
        udp_sum = 0xffff;
    }
    packet[26..28].copy_from_slice(&udp_sum.to_be_bytes());
    Some(packet)
}

fn checksum(data: &[u8]) -> u16 {
    let mut sum = 0u32;
    let mut index = 0;
    while index + 1 < data.len() {
        sum += u32::from(u16::from_be_bytes([data[index], data[index + 1]]));
        index += 2;
    }
    if index < data.len() {
        sum += u32::from(data[index]) << 8;
    }
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_udp_and_rejects_other_protocols() {
        let src = Ipv4Addr::new(10, 66, 0, 2);
        let dst = Ipv4Addr::new(203, 0, 113, 9);
        let packet = build_udp_v4(src, 50000, dst, 27015, b"hello").unwrap();
        let parsed = parse_udp_v4(&packet).unwrap();
        assert_eq!(parsed.src, src);
        assert_eq!(parsed.dst, dst);
        assert_eq!(parsed.src_port, 50000);
        assert_eq!(parsed.dst_port, 27015);
        assert_eq!(parsed.payload, b"hello");
        let mut tcp = packet.clone();
        tcp[9] = 6;
        assert!(parse_udp_v4(&tcp).is_none());
        let mut v6 = packet.clone();
        v6[0] = 0x60;
        assert!(parse_udp_v4(&v6).is_none());
        let mut frag = packet.clone();
        frag[6] = 0x20;
        assert!(parse_udp_v4(&frag).is_none());
    }

    #[test]
    fn rejects_truncated_and_oversized_payloads() {
        assert!(parse_udp_v4(&[0x45; 10]).is_none());
        assert!(build_udp_v4(
            Ipv4Addr::LOCALHOST,
            1,
            Ipv4Addr::LOCALHOST,
            2,
            &vec![0u8; 70_000]
        )
        .is_none());
    }
}
