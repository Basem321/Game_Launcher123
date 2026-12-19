//! Event-driven direct relay worker: nonblocking sockets, bounded queues.

use super::local_relay::RelaySessionStats;
use super::queue::QueueUsage;
use super::session::ClientSession;
use crate::config::{ResourceLimits, MAX_DATAGRAM};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(super) fn run_direct(
    listener: UdpSocket,
    destination: SocketAddr,
    limits: ResourceLimits,
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<RelaySessionStats>>,
) {
    let mut sessions: HashMap<SocketAddr, ClientSession> = HashMap::new();
    let mut usage = QueueUsage::default();
    let mut buffer = vec![0u8; MAX_DATAGRAM + 1];
    while !stop.load(Ordering::Acquire) {
        let now = unix_ms();
        expire_sessions(&mut sessions, &mut usage, &stats, now, &limits);
        for _ in 0..32 {
            match listener.recv_from(&mut buffer) {
                Ok((length, client)) => {
                    accept_client(
                        destination,
                        &limits,
                        &stats,
                        &mut sessions,
                        &mut usage,
                        client,
                        &buffer[..length],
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
        pump_sessions(
            &listener,
            destination,
            &limits,
            &stats,
            &mut sessions,
            &mut usage,
            &mut buffer,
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
fn accept_client(
    destination: SocketAddr,
    limits: &ResourceLimits,
    stats: &Arc<Mutex<RelaySessionStats>>,
    sessions: &mut HashMap<SocketAddr, ClientSession>,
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
        match ClientSession::new(destination, now, limits.client_packets_per_second) {
            Ok(session) => {
                sessions.insert(client, session);
            }
            Err(_) => {
                bump(stats, |stats| stats.socket_errors += 1);
                return;
            }
        }
    }
    let session = sessions
        .get_mut(&client)
        .expect("session inserted or present above");
    session.last_activity_ms = now;
    if !session.limiter.allow(now) {
        bump(stats, |stats| stats.rate_limited += 1);
        return;
    }
    bump(stats, |stats| stats.datagrams_in += 1);
    match session.upstream.send_to(payload, destination) {
        Ok(_) => bump(stats, |stats| stats.datagrams_out += 1),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
            let own = session.queue.usage();
            let count_left = limits
                .max_queue_datagrams
                .saturating_sub(usage.datagrams.saturating_sub(own.datagrams));
            let bytes_left = limits
                .max_queue_bytes
                .saturating_sub(usage.bytes.saturating_sub(own.bytes));
            if session.queue.push(payload.to_vec(), count_left, bytes_left) {
                usage.add(payload.len());
            } else {
                bump(stats, |stats| stats.queue_dropped += 1);
            }
        }
        Err(_) => bump(stats, |stats| stats.socket_errors += 1),
    }
}

#[allow(clippy::too_many_arguments)]
fn pump_sessions(
    listener: &UdpSocket,
    destination: SocketAddr,
    limits: &ResourceLimits,
    stats: &Arc<Mutex<RelaySessionStats>>,
    sessions: &mut HashMap<SocketAddr, ClientSession>,
    usage: &mut QueueUsage,
    buffer: &mut [u8],
    now: u64,
) {
    for (client, session) in sessions.iter_mut() {
        for _ in 0..32 {
            match session.upstream.recv_from(buffer) {
                Ok((length, source)) if source == destination && length <= limits.max_payload => {
                    if listener.send_to(&buffer[..length], client).is_ok() {
                        session.last_activity_ms = now;
                    } else {
                        bump(stats, |stats| stats.socket_errors += 1);
                    }
                }
                Ok(_) => bump(stats, |stats| stats.invalid_packets += 1),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    bump(stats, |stats| stats.socket_errors += 1);
                    break;
                }
            }
        }
        while let Some(packet) = session.queue.pop() {
            let packet_len = packet.len();
            usage.remove(packet_len);
            match session.upstream.send_to(&packet, destination) {
                Ok(_) => bump(stats, |stats| stats.datagrams_out += 1),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    let own = session.queue.usage();
                    let count_left = limits
                        .max_queue_datagrams
                        .saturating_sub(usage.datagrams.saturating_sub(own.datagrams));
                    let bytes_left = limits
                        .max_queue_bytes
                        .saturating_sub(usage.bytes.saturating_sub(own.bytes));
                    if session.queue.push(packet, count_left, bytes_left) {
                        usage.add(packet_len);
                    } else {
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
    sessions: &mut HashMap<SocketAddr, ClientSession>,
    usage: &mut QueueUsage,
    stats: &Arc<Mutex<RelaySessionStats>>,
    now: u64,
    limits: &ResourceLimits,
) {
    let before = sessions.len();
    sessions.retain(|_, session| {
        let keep = now.saturating_sub(session.last_activity_ms)
            < limits.session_idle_seconds.saturating_mul(1000);
        if !keep {
            let own = session.queue.usage();
            usage.datagrams = usage.datagrams.saturating_sub(own.datagrams);
            usage.bytes = usage.bytes.saturating_sub(own.bytes);
        }
        keep
    });
    let expired = before - sessions.len();
    if expired > 0 {
        bump(stats, |stats| {
            stats.expired_sessions += expired as u64;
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
