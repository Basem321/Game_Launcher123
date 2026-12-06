use radial_discovery::discover_and_deduplicate;

fn main() {
    if std::env::args_os().len() != 1 {
        std::process::exit(2);
    }
    match snapshot_json() {
        Ok(json) => println!("{json}"),
        Err(_) => std::process::exit(1),
    }
}

fn snapshot_json() -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&discover_and_deduplicate())
}
