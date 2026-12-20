//! Alternating direct and relayed UDP echo measurements.

use super::identity::ClientIdentity;
use super::session::{unix_ms, validate_endpoint, RemoteClient};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

pub const MIN_SAMPLES_PER_PATH: usize = 100;
pub const MAX_SAMPLES_PER_PATH: usize = 1000;
pub const MEASURE_NOTE: &str =
    "UDP echo probe round-trip measurements; not a guarantee of game ping or lower ping";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LatencyStats {
    pub n: usize,
    pub received: usize,
    pub loss: f64,
    pub min_ms: Option<f64>,
    pub mean_ms: Option<f64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
}

pub fn compute_stats(sent: usize, samples: &[f64]) -> LatencyStats {
    let valid: Vec<f64> = samples
        .iter()
        .copied()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .collect();
    let received = valid.len();
    let loss = if sent == 0 {
        0.0
    } else {
        ((sent.saturating_sub(received)) as f64 / sent as f64).clamp(0.0, 1.0)
    };
    if valid.is_empty() {
        return LatencyStats {
            n: sent,
            received: 0,
            loss,
            min_ms: None,
            mean_ms: None,
            p50_ms: None,
            p95_ms: None,
            p99_ms: None,
        };
    }
    let mut sorted = valid.clone();
    sorted.sort_by(f64::total_cmp);
    let sum: f64 = sorted.iter().sum();
    LatencyStats {
        n: sent,
        received,
        loss,
        min_ms: sorted.first().copied(),
        mean_ms: Some(sum / sorted.len() as f64),
        p50_ms: Some(percentile(&sorted, 50.0)),
        p95_ms: Some(percentile(&sorted, 95.0)),
        p99_ms: Some(percentile(&sorted, 99.0)),
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeasureReport {
    pub samples_per_path: usize,
    pub direct: LatencyStats,
    pub relay: LatencyStats,
    /// `relay.mean_ms - direct.mean_ms`; negative means relay was lower.
    pub relay_minus_direct_mean_ms: Option<f64>,
    /// `relay.p95_ms - direct.p95_ms`; negative means relay was lower.
    pub relay_minus_direct_p95_ms: Option<f64>,
    pub note: String,
}

pub struct MeasureConfig {
    pub identity: ClientIdentity,
    pub server_public: [u8; 32],
    pub relay_addr: SocketAddr,
    pub target: SocketAddr,
    pub samples_per_path: usize,
    pub timeout: Duration,
    pub interval: Duration,
}

impl MeasureConfig {
    pub fn validate(&self) -> Result<()> {
        validate_endpoint(self.relay_addr)?;
        validate_endpoint(self.target)?;
        if !(MIN_SAMPLES_PER_PATH..=MAX_SAMPLES_PER_PATH).contains(&self.samples_per_path) {
            return Err(EngineError::invalid(format!(
                "measurement requires {MIN_SAMPLES_PER_PATH}-{MAX_SAMPLES_PER_PATH} samples per path"
            )));
        }
        if self.timeout < Duration::from_millis(10) || self.timeout > Duration::from_secs(5) {
            return Err(EngineError::invalid(
                "measurement timeout must be between 10 ms and 5 s",
            ));
        }
        if self.interval > Duration::from_secs(2) {
            return Err(EngineError::invalid(
                "measurement interval must not exceed 2 s",
            ));
        }
        Ok(())
    }
}

pub fn measure_direct_vs_relay(config: &MeasureConfig) -> Result<MeasureReport> {
    config.validate()?;
    let bind: SocketAddr = if config.target.is_ipv4() {
        "0.0.0.0:0".parse().expect("static loopback bind")
    } else {
        "[::]:0".parse().expect("static loopback bind")
    };
    let direct = UdpSocket::bind(bind)
        .map_err(|error| EngineError::io("bind direct probe socket", &error))?;
    direct
        .connect(config.target)
        .map_err(|error| EngineError::io("connect direct probe socket", &error))?;
    let mut relay = RemoteClient::connect(
        config.identity.clone(),
        config.server_public,
        config.relay_addr,
        config.timeout.max(Duration::from_secs(2)),
    )?;
    relay.set_destination(config.target)?;
    let mut direct_samples = Vec::new();
    let mut relay_samples = Vec::new();
    let mut buffer = [0u8; 2048];
    for index in 0..config.samples_per_path {
        let direct_first = index % 2 == 0;
        if direct_first {
            if let Some(rtt) = probe_direct(&direct, &mut buffer, index, config.timeout) {
                direct_samples.push(rtt);
            }
            if let Some(rtt) = probe_relay(&mut relay, index, config.timeout) {
                relay_samples.push(rtt);
            }
        } else {
            if let Some(rtt) = probe_relay(&mut relay, index, config.timeout) {
                relay_samples.push(rtt);
            }
            if let Some(rtt) = probe_direct(&direct, &mut buffer, index, config.timeout) {
                direct_samples.push(rtt);
            }
        }
        if !config.interval.is_zero() && index + 1 < config.samples_per_path {
            thread::sleep(config.interval);
        }
    }
    relay.close();
    let direct_stats = compute_stats(config.samples_per_path, &direct_samples);
    let relay_stats = compute_stats(config.samples_per_path, &relay_samples);
    let mean_delta = match (direct_stats.mean_ms, relay_stats.mean_ms) {
        (Some(d), Some(r)) => Some(r - d),
        _ => None,
    };
    let p95_delta = match (direct_stats.p95_ms, relay_stats.p95_ms) {
        (Some(d), Some(r)) => Some(r - d),
        _ => None,
    };
    Ok(MeasureReport {
        samples_per_path: config.samples_per_path,
        direct: direct_stats,
        relay: relay_stats,
        relay_minus_direct_mean_ms: mean_delta,
        relay_minus_direct_p95_ms: p95_delta,
        note: MEASURE_NOTE.to_owned(),
    })
}

fn sample_payload(tag: u8, index: usize, now_ms: u64) -> [u8; 16] {
    let mut payload = [0u8; 16];
    payload[0] = tag;
    payload[1] = 1;
    payload[2..4].copy_from_slice(&(index as u16).to_be_bytes());
    payload[4..12].copy_from_slice(&now_ms.to_be_bytes());
    payload[12..16].copy_from_slice(&(now_ms as u32).rotate_left(7).to_be_bytes());
    payload
}

fn probe_direct(
    socket: &UdpSocket,
    buffer: &mut [u8; 2048],
    index: usize,
    timeout: Duration,
) -> Option<f64> {
    let payload = sample_payload(b'D', index, unix_ms());
    let started = Instant::now();
    socket.send(&payload).ok()?;
    let deadline = started + timeout;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        socket
            .set_read_timeout(Some((deadline - now).max(Duration::from_millis(1))))
            .ok()?;
        match socket.recv(buffer) {
            Ok(size) if buffer[..size] == payload => {
                return Some(started.elapsed().as_secs_f64() * 1000.0)
            }
            Ok(_) => continue,
            Err(_) => return None,
        }
    }
}

fn probe_relay(client: &mut RemoteClient, index: usize, timeout: Duration) -> Option<f64> {
    let payload = sample_payload(b'R', index, unix_ms());
    client.echo(&payload, timeout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_are_bounded_and_percentiles_follow_sorted_samples() {
        let empty = compute_stats(100, &[]);
        assert_eq!(empty.received, 0);
        assert_eq!(empty.loss, 1.0);
        assert!(empty.p95_ms.is_none());
        let samples: Vec<f64> = (1..=100).map(|value| value as f64).collect();
        let stats = compute_stats(100, &samples);
        assert_eq!(stats.min_ms, Some(1.0));
        assert_eq!(stats.mean_ms, Some(50.5));
        assert_eq!(stats.p50_ms, Some(50.0));
        assert_eq!(stats.p95_ms, Some(95.0));
        assert_eq!(stats.p99_ms, Some(99.0));
        let lossy = compute_stats(100, &[10.0, f64::NAN, -1.0, 20.0]);
        assert_eq!(lossy.received, 2);
        assert!((lossy.loss - 0.98).abs() < 1e-9);
        assert!(compute_stats(0, &[]).loss.abs() < 1e-9);
    }

    #[test]
    fn measure_config_requires_enough_samples_and_valid_endpoints() {
        let identity = ClientIdentity::from_secret([1u8; 32]);
        let config = MeasureConfig {
            identity,
            server_public: [2u8; 32],
            relay_addr: "127.0.0.1:41820".parse().unwrap(),
            target: "127.0.0.1:27015".parse().unwrap(),
            samples_per_path: 99,
            timeout: Duration::from_millis(100),
            interval: Duration::from_millis(0),
        };
        assert!(config.validate().is_err());
        let mut valid = config;
        valid.samples_per_path = 100;
        valid.validate().unwrap();
        valid.target = "0.0.0.0:27015".parse().unwrap();
        assert!(valid.validate().is_err());
    }
}
