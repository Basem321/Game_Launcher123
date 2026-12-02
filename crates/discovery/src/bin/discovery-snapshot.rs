use radial_core::models::DetectedGame;
use radial_discovery::discover_and_deduplicate;
use std::path::PathBuf;

fn main() {
    let Some(output) = std::env::args_os().nth(1).map(PathBuf::from) else {
        std::process::exit(2);
    };
    let result = write_snapshot(output);
    if result.is_err() { std::process::exit(1); }
}

fn write_snapshot(path: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let games: Vec<DetectedGame> = discover_and_deduplicate();
    std::fs::write(path, serde_json::to_vec_pretty(&games)?)?;
    Ok(())
}
