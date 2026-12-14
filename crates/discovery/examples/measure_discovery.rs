//! Per-provider discovery timing diagnostic (support tool).
//! Usage: cargo run -p radial-discovery --example measure_discovery --release
use radial_discovery::providers::default_providers;
use std::time::Instant;

fn main() {
    let providers = default_providers();
    let mut total = 0u128;
    for provider in &providers {
        let started = Instant::now();
        let games = provider.discover();
        let elapsed = started.elapsed();
        total += elapsed.as_millis();
        println!(
            "provider {} duration_ms={} games={}",
            provider.name(),
            elapsed.as_millis(),
            games.len()
        );
    }
    println!("serial_total_ms={total}");
}
