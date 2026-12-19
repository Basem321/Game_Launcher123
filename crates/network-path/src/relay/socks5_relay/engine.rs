//! Worker loop and per-client sessions for the loopback SOCKS5 UDP relay.

use super::super::local_relay::RelaySessionStats;
use super::super::queue::{PacketQueue, QueueUsage};
use super::super::rate_limit::TokenBucket;
use super::super::socks5::Socks5UdpAssociation;
use crate::config::{ResourceLimits, MAX_DATAGRAM};
use crate::protocol::Destination;
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

struct SocksClient {
    association: Socks5UdpAssociation,
    queue: PacketQueue,
    limiter: TokenBucket,
    last_activity_ms: u64,
}

pub(super) fn run_socks(
    listener: UdpSocket,
    proxy: SocketAddr,
    destination: SocketAddr,
    auth: Option<(String, String)>,
    limits: ResourceLimits,
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<RelaySessionStats>>,
) {
    let destination_meta = Destination::from_socket(destination);
    let mut sessions: HashMap<SocketAddr, SocksClient> = HashMap::new();
    let mut usage = QueueUsage::default();
    let mut buffer = vec![0u8; MAX_DATAGRAM + 1];
    while !stop.load(Ordering::Acquire) {
        let now = unix_ms();
        expire_sessions(&mut sessions, &mut usage, &stats, now, &limits);
        for _ in 0..32 {
            match listener.recv_from(&mut buffer) {
                Ok((length, client)) => {
                    let payload = &buffer[..length];
                    accept(
                        &proxy,
                        &destination,
                        &destination_meta,
                        auth.as_ref(),
                        &limits,
                        &stats,
                        &mut sessions,
                        &mut usage,
                        client,
                        payload,
                        now,
                    );
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    bump(&stats, |stats| stats.socket_errors += 1);
                    break;
                }
            }
        }
        pump(
            &listener,
            &destination_meta,
            &limits,
            &stats,
            &mut sessions,
            &mut usage,
            now,
        );
        thread::sleep(Duration::from_millis(1));
    }
    sessions.clear();
    bump(&stats, |stats| {
        stats.active_sessions = 0;
        stats.queued_datagrams = 0;
        stats.queued_bytes = 0;
    });
}

#[allow(clippy::too_many_arguments)]
fn accept(
    proxy: &SocketAddr,
    destination: &SocketAddr,
    destination_meta: &Destination,
    auth: Option<&(String, String)>,
    limits: &ResourceLimits,
    stats: &Arc<Mutex<RelaySessionStats>>,
    sessions: &mut HashMap<SocketAddr, SocksClient>,
    usage: &mut QueueUsage,
    client: SocketAddr,
    payload: &[u8],
    now: u64,
) {
    if !client.ip().is_loopback() || payload.len() > limits.max_payload {
        bump(stats, |stats| stats.invalid_packets += 1);
        return;
    }
    if !sessions.contains_key(&client) {
        if sessions.len() >= limits.max_sessions {
            bump(stats, |stats| stats.queue_dropped += 1);
            return;
        }
        let credentials = auth.map(|(user, pass)| (user.as_str(), pass.as_str()));
        let association = match Socks5UdpAssociation::connect(*proxy, credentials, CONNECT_TIMEOUT)
        {
            Ok(association) => association,
            Err(_) => {
                bump(stats, |stats| stats.socket_errors += 1);
                return;
            }
        };
        if association.set_nonblocking(true).is_err() {
            bump(stats, |stats| stats.socket_errors += 1);
            return;
        }
        sessions.insert(
            client,
            SocksClient {
                association,
                queue: PacketQueue::new(),
                limiter: TokenBucket::new(limits.client_packets_per_second, now),
                last_activity_ms: now,
            },
        );
    }
    let session = sessions
        .get_mut(&client)
        .expect("session inserted or present");
    session.last_activity_ms = now;
    if !session.limiter.allow(now) {
        bump(stats, |stats| stats.rate_limited += 1);
        return;
    }
    bump(stats, |stats| stats.datagrams_in += 1);
    match session.association.send_to(destination_meta, payload) {
        Ok(_) => bump(stats, |stats| stats.datagrams_out += 1),
        Err(error) if error.code == "WouldBlock" => {
            if !push_queued(session, usage, limits, payload.to_vec()) {
                bump(stats, |stats| stats.queue_dropped += 1);
            }
        }
        Err(_) => bump(stats, |stats| stats.socket_errors += 1),
    }
    let _ = destination;
}

fn push_queued(
    session: &mut SocksClient,
    usage: &mut QueueUsage,
    limits: &ResourceLimits,
    packet: Vec<u8>,
) -> bool {
    let own = session.queue.usage();
    let count_left = limits
        .max_queue_datagrams
        .saturating_sub(usage.datagrams.saturating_sub(own.datagrams));
    let bytes_left = limits
        .max_queue_bytes
        .saturating_sub(usage.bytes.saturating_sub(own.bytes));
    let length = packet.len();
    if session.queue.push(packet, count_left, bytes_left) {
        usage.add(length);
        true
    } else {
        false
    }
}

fn pump(
    listener: &UdpSocket,
    destination_meta: &Destination,
    limits: &ResourceLimits,
    stats: &Arc<Mutex<RelaySessionStats>>,
    sessions: &mut HashMap<SocketAddr, SocksClient>,
    usage: &mut QueueUsage,
    now: u64,
) {
    for (client, session) in sessions.iter_mut() {
        for _ in 0..32 {
            match session.association.try_recv_from() {
                Ok(Some((returned, payload))) => {
                    if returned == *destination_meta && payload.len() <= limits.max_payload {
                        if listener.send_to(&payload, client).is_ok() {
                            session.last_activity_ms = now;
                        } else {
                            bump(stats, |stats| stats.socket_errors += 1);
                        }
                    } else {
                        bump(stats, |stats| stats.invalid_packets += 1);
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    bump(stats, |stats| stats.socket_errors += 1);
                    break;
                }
            }
        }
        while let Some(packet) = session.queue.pop() {
            let length = packet.len();
            usage.remove(length);
            match session.association.send_to(destination_meta, &packet) {
                Ok(_) => bump(stats, |stats| stats.datagrams_out += 1),
                Err(error) if error.code == "WouldBlock" => {
                    if !push_queued(session, usage, limits, packet) {
                        bump(stats, |stats| stats.queue_dropped += 1);
                    }
                    break;
                }
                Err(_) => bump(stats, |stats| stats.socket_errors += 1),
            }
        }
    }
    bump(stats, |stats| {
        stats.active_sessions = sessions.len();
        stats.queued_datagrams = usage.datagrams;
        stats.queued_bytes = usage.bytes;
    });
}

fn expire_sessions(
    sessions: &mut HashMap<SocketAddr, SocksClient>,
    usage: &mut QueueUsage,
    stats: &Arc<Mutex<RelaySessionStats>>,
    now: u64,
    limits: &ResourceLimits,
) {
    let before = sessions.len();
    let mut dropped = 0usize;
    sessions.retain(|_, session| {
        let keep = now.saturating_sub(session.last_activity_ms)
            < limits.session_idle_seconds.saturating_mul(1000);
        if !keep {
            let own = session.queue.usage();
            usage.datagrams = usage.datagrams.saturating_sub(own.datagrams);
            usage.bytes = usage.bytes.saturating_sub(own.bytes);
            dropped = dropped.saturating_add(own.datagrams);
        }
        keep
    });
    let expired = before - sessions.len();
    if expired > 0 {
        bump(stats, |stats| {
            stats.expired_sessions += expired as u64;
            stats.queue_dropped += dropped as u64;
            stats.active_sessions = sessions.len();
        });
    }
}

fn bump(stats: &Arc<Mutex<RelaySessionStats>>, update: impl FnOnce(&mut RelaySessionStats)) {
    let mut guard = stats
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    update(&mut guard);
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(1)
}
