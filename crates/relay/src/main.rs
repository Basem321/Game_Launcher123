//! Standalone relay CLI: keygen, add-client, link, check, serve.

use radial_relay::files;
use radial_relay::RelayServer;
use std::collections::HashMap;
use std::path::PathBuf;

fn usage() -> &'static str {
    "Usage:
  radial-relay keygen --out-dir DIR --host HOST --port PORT [--listen ADDR]
  radial-relay add-client --data-dir DIR --name NAME --public-key BASE64URL
  radial-relay link --data-dir DIR
  radial-relay check --data-dir DIR
  radial-relay serve --data-dir DIR"
}

fn parse(args: &[String]) -> Result<(String, HashMap<String, String>), String> {
    let Some(command) = args.first() else {
        return Err(usage().to_owned());
    };
    if args.len() == 1 && matches!(command.as_str(), "help" | "--help" | "-h") {
        return Ok(("help".to_owned(), HashMap::new()));
    }
    if command.starts_with('-') {
        return Err(usage().to_owned());
    }
    let mut options = HashMap::new();
    let mut index = 1;
    while index < args.len() {
        let arg = &args[index];
        let Some(name) = arg.strip_prefix("--") else {
            return Err(format!("unexpected argument: {arg}"));
        };
        let (key, value) = match name.split_once('=') {
            Some((key, value)) => (key.to_owned(), value.to_owned()),
            None => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --{name}"));
                };
                index += 1;
                (name.to_owned(), value.clone())
            }
        };
        if options.insert(key.clone(), value).is_some() {
            return Err(format!("duplicate option --{key}"));
        }
        index += 1;
    }
    Ok((command.clone(), options))
}

fn required<'a>(options: &'a HashMap<String, String>, name: &str) -> Result<&'a str, String> {
    options
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| format!("missing required option --{name}"))
}

fn reject_unknown(options: &HashMap<String, String>, allowed: &[&str]) -> Result<(), String> {
    if let Some(key) = options.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("unknown option --{key}"));
    }
    Ok(())
}

fn data_dir(options: &HashMap<String, String>) -> Result<PathBuf, String> {
    Ok(PathBuf::from(required(options, "data-dir")?))
}

fn run(args: &[String]) -> Result<(), String> {
    let (command, options) = parse(args)?;
    match command.as_str() {
        "keygen" => {
            reject_unknown(&options, &["out-dir", "host", "port", "listen"])?;
            let dir = PathBuf::from(required(&options, "out-dir")?);
            let host = required(&options, "host")?;
            let port: u16 = required(&options, "port")?
                .parse()
                .map_err(|_| "port must be a number 1-65535".to_owned())?;
            let listen = options.get("listen").map(String::as_str);
            println!("{}", files::keygen(&dir, host, port, listen)?);
        }
        "add-client" => {
            reject_unknown(&options, &["data-dir", "name", "public-key"])?;
            let dir = data_dir(&options)?;
            let name = required(&options, "name")?;
            let key = required(&options, "public-key")?;
            println!("{}", files::add_client(&dir, name, key)?);
        }
        "link" => {
            reject_unknown(&options, &["data-dir"])?;
            let dir = data_dir(&options)?;
            println!("{}", files::link(&dir)?);
        }
        "check" => {
            reject_unknown(&options, &["data-dir"])?;
            let dir = data_dir(&options)?;
            println!("{}", files::check(&dir)?);
        }
        "serve" => {
            reject_unknown(&options, &["data-dir"])?;
            let dir = data_dir(&options)?;
            println!("{}", files::check(&dir)?);
            let server = RelayServer::from_dir(&dir)?;
            server.run_forever()?;
        }
        "help" => println!("{}", usage()),
        _ => return Err(format!("unknown command: {command}\n{}", usage())),
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(error) = run(&args) {
        eprintln!("radial-relay: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parser_requires_command_values_and_rejects_unknowns() {
        let parsed = parse(&[
            "keygen".into(),
            "--out-dir".into(),
            "d".into(),
            "--host=relay.example".into(),
            "--port".into(),
            "41820".into(),
        ])
        .unwrap();
        assert_eq!(parsed.0, "keygen");
        assert_eq!(parsed.1.get("host").unwrap(), "relay.example");
        assert!(parse(&[]).is_err());
        for flag in ["help", "--help", "-h"] {
            let (command, options) = parse(&[flag.into()]).unwrap();
            assert_eq!(command, "help");
            assert!(options.is_empty());
        }
        assert!(parse(&["--help".into(), "--extra".into()]).is_err());
        assert!(parse(&["check".into(), "--data-dir".into()]).is_err());
        assert!(reject_unknown(&parsed.1, &["out-dir"]).is_err());
    }
}
