//! Release-mode microbenchmarks for the user-mode Network Path crate.
//! Loopback-only and read-only; no elevated mutations or real game traffic.
//! Run: cargo run -p radial-network-path --release --example benchmarks

use radial_network_path::adapters::enumerate_adapters;
use radial_network_path::config::{ResourceLimits, SchedulingPolicy};
use radial_network_path::multipath::{Acceptance, ReplayWindow};
use radial_network_path::protocol::{Direction, Keyring, MessageType, Packet};
use radial_network_path::routes::{
    JournalStore, RouteBackend, RouteEntry, RouteJournal, RouteService, RouteSpec,
};
use radial_network_path::simulation::run_reference_scenario;
use radial_network_path::LocalUdpRelay;
use serde_json::json;
use std::net::UdpSocket;
use std::thread;
use std::time::{Duration, Instant};

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn summarize(name: &str, unit: &str, mut samples: Vec<f64>, extra: serde_json::Value) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean = samples.iter().sum::<f64>() / samples.len().max(1) as f64;
    let mut report = json!({
        "benchmark": name,
        "n": samples.len(),
        "unit": unit,
        "mean": mean,
        "p50": percentile(&samples, 0.50),
        "p95": percentile(&samples, 0.95),
        "p99": percentile(&samples, 0.99),
        "max": samples.last().copied().unwrap_or(0.0),
        "env": format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH),
    });
    if let (Some(target), Some(extra)) = (report.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    println!("{report}");
}

fn benchmark_protocol() {
    let keys = Keyring::new([0x42; 32]);
    let payload = vec![0xA5u8; 1200];
    let iterations = 20_000u64;
    let now_ms = 1_700_000_000_000u64;
    let mut seal_us = Vec::with_capacity(iterations as usize);
    let mut open_us = Vec::with_capacity(iterations as usize);
    let mut checksum = 0u64;
    for sequence in 1..=iterations {
        let packet = Packet::new(
            MessageType::Data,
            0x5544_3322_1100,
            sequence,
            1,
            now_ms,
            payload.clone(),
        );
        let started = Instant::now();
        let wire = packet
            .seal(&keys, Direction::ClientToPeer, 1400)
            .expect("seal benchmark packet");
        seal_us.push(started.elapsed().as_nanos() as f64 / 1000.0);
        let started = Instant::now();
        let opened = Packet::open(&wire, &keys, Direction::ClientToPeer, now_ms, 1400)
            .expect("open benchmark packet");
        open_us.push(started.elapsed().as_nanos() as f64 / 1000.0);
        assert_eq!(opened.payload.len(), payload.len());
        checksum ^= opened.header.sequence ^ u64::from(opened.payload[0]);
    }
    assert_ne!(checksum, 0);
    let extra = json!({ "payload_bytes": payload.len(), "wire_bytes": 1256 });
    summarize("protocol_seal_1200b", "us/op", seal_us, extra.clone());
    summarize("protocol_open_1200b", "us/op", open_us, extra);
}

fn benchmark_replay() {
    let mut window = ReplayWindow::new(1024);
    assert!(matches!(window.accept(1), Acceptance::First));
    let batches = 200u64;
    let mut samples = Vec::with_capacity(batches as usize);
    let mut sequence = 1u64;
    for _ in 0..batches {
        let started = Instant::now();
        for _ in 0..1_000 {
            sequence += 1;
            assert!(matches!(window.accept(sequence), Acceptance::Newest));
        }
        samples.push(started.elapsed().as_nanos() as f64 / 1_000_000.0);
    }
    summarize(
        "replay_window_sequential",
        "us/op",
        samples,
        json!({ "window_bits": 1024, "batch_ops": 1000 }),
    );
}

fn benchmark_simulation() {
    for policy in [
        SchedulingPolicy::SingleBest,
        SchedulingPolicy::ControlledDuplication,
        SchedulingPolicy::Adaptive,
    ] {
        let rounds = 120u64;
        let mut samples = Vec::with_capacity(rounds as usize);
        let mut last = None;
        for seed in 1..=rounds {
            let started = Instant::now();
            let summary = run_reference_scenario(seed, policy).expect("scenario");
            samples.push(started.elapsed().as_nanos() as f64 / 1000.0);
            last = Some(summary);
        }
        let summary = last.expect("at least one scenario");
        let first = run_reference_scenario(42, policy).expect("determinism pass");
        let second = run_reference_scenario(42, policy).expect("determinism pass");
        assert_eq!(first, second, "reference scenario must be deterministic");
        let name = format!("simulation_{policy:?}").to_lowercase();
        summarize(
            &name,
            "us/scenario",
            samples,
            json!({
                "healthy_paths": summary.healthy_paths,
                "forwarded_messages": summary.forwarded_messages,
                "forwarded_bytes": summary.forwarded_bytes,
                "selected_paths": summary.selected_paths,
                "events": summary.events.len(),
                "deterministic": true,
            }),
        );
    }
}

fn benchmark_relay() {
    let echo = UdpSocket::bind("127.0.0.1:0").expect("bind loopback echo");
    let destination = echo.local_addr().expect("echo address");
    let iterations = 300usize;
    let expected = iterations + 20;
    let echo_thread = thread::spawn(move || {
        echo.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut buffer = [0u8; 1500];
        for _ in 0..expected {
            let (length, client) = echo.recv_from(&mut buffer).expect("echo recv");
            echo.send_to(&buffer[..length], client).expect("echo send");
        }
    });
    let relay_bind = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut relay =
        LocalUdpRelay::start_direct(relay_bind, destination, ResourceLimits::default()).unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = [0x5Au8; 256];
    let mut buffer = [0u8; 512];
    let mut samples = Vec::with_capacity(iterations);
    for round in 0..expected {
        let started = Instant::now();
        client.send_to(&payload, relay.local_addr()).unwrap();
        let (length, source) = client.recv_from(&mut buffer).unwrap();
        let elapsed = started.elapsed().as_nanos() as f64 / 1000.0;
        assert_eq!(source, relay.local_addr());
        assert_eq!(&buffer[..length], &payload);
        if round >= 20 {
            samples.push(elapsed);
        }
    }
    let stats = relay.stats();
    relay.stop().unwrap();
    echo_thread.join().unwrap();
    summarize(
        "relay_direct_loopback_rtt",
        "us/roundtrip",
        samples,
        json!({
            "payload_bytes": payload.len(),
            "datagrams_in": stats.datagrams_in,
            "datagrams_out": stats.datagrams_out,
            "queue_dropped": stats.queue_dropped,
        }),
    );
}

struct MemoryBackend {
    routes: Vec<RouteEntry>,
}
impl RouteBackend for MemoryBackend {
    fn list_routes(&self) -> radial_network_path::Result<Vec<RouteEntry>> {
        Ok(self.routes.clone())
    }
    fn create_host_route(&self, _spec: &RouteSpec) -> radial_network_path::Result<()> {
        Ok(())
    }
    fn delete_host_route(&self, _spec: &RouteSpec) -> radial_network_path::Result<()> {
        Ok(())
    }
    fn is_elevated(&self) -> bool {
        true
    }
}
struct MemoryStore {
    journal: std::cell::RefCell<RouteJournal>,
}

impl JournalStore for MemoryStore {
    fn load_journal(&self) -> radial_network_path::Result<RouteJournal> {
        Ok(self.journal.borrow().clone())
    }

    fn save_journal(&self, journal: &RouteJournal) -> radial_network_path::Result<()> {
        journal.validate()?;
        *self.journal.borrow_mut() = journal.clone();
        Ok(())
    }
}

fn benchmark_routes() {
    let backend = MemoryBackend { routes: Vec::new() };
    let store = MemoryStore {
        journal: std::cell::RefCell::new(RouteJournal::default()),
    };
    let mut service = RouteService::new(Box::new(backend), Box::new(store));
    let spec = RouteSpec {
        destination: "203.0.113.9".parse().unwrap(),
        prefix_len: 32,
        interface_index: 7,
        next_hop: Some("192.0.2.1".parse().unwrap()),
        metric: 25,
    };
    let rounds = 2_000u64;
    let mut samples = Vec::with_capacity(rounds as usize);
    for round in 0..rounds {
        let now_ms = 1_000_000 + round * 10;
        let started = Instant::now();
        let preview = service.preview(spec.clone(), now_ms).unwrap();
        assert!(preview.can_apply);
        let applied = service
            .apply(&preview.confirmation_token, now_ms + 1)
            .unwrap();
        assert_eq!(applied.journal_records, 1);
        let restored = service.restore(now_ms + 2).unwrap();
        assert_eq!(restored.restored.len(), 1);
        assert_eq!(restored.remaining_owned, 0);
        samples.push(started.elapsed().as_nanos() as f64 / 1000.0);
    }
    summarize(
        "route_preview_apply_restore_memory",
        "us/cycle",
        samples,
        json!({ "rounds": rounds, "os_mutations": 0 }),
    );
}

fn benchmark_adapters() {
    let rounds = 60u64;
    let mut samples = Vec::with_capacity(rounds as usize);
    let mut adapter_count = 0usize;
    let mut tunnel_count = 0usize;
    for _ in 0..rounds {
        let started = Instant::now();
        let snapshot = enumerate_adapters().expect("read-only adapter enumeration");
        samples.push(started.elapsed().as_nanos() as f64 / 1000.0);
        assert!(snapshot.read_only);
        adapter_count = snapshot.adapters.len();
        tunnel_count = snapshot
            .adapters
            .iter()
            .filter(|adapter| adapter.tunnel_like)
            .count();
    }
    summarize(
        "adapters_read_only_enumeration",
        "us/call",
        samples,
        json!({ "adapters": adapter_count, "tunnel_like": tunnel_count, "read_only": true }),
    );
}

fn main() {
    benchmark_protocol();
    benchmark_replay();
    benchmark_simulation();
    benchmark_relay();
    benchmark_routes();
    benchmark_adapters();
}
