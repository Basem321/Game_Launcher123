use radial_discovery::{discover_and_deduplicate, discover_folder_roots};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let games = if args.is_empty() {
        discover_and_deduplicate()
    } else if args.len() == 2 && args[0] == "--root" {
        let root = PathBuf::from(&args[1]);
        discover_folder_roots(&[root], &[])
    } else {
        std::process::exit(2);
    };
    match serde_json::to_string_pretty(&games) {
        Ok(json) => println!("{json}"),
        Err(_) => std::process::exit(1),
    }
}
