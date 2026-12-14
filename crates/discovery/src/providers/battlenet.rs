use super::common::{find_named_dirs, first_exe, game, path_string, percent_encode, program_files};
use super::GameProvider;
use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const PRODUCTS_JSON: &str = include_str!("../../../../assets/data/battlenet_products.json");

fn products() -> HashMap<String, String> {
    serde_json::from_str(PRODUCTS_JSON).unwrap_or_default()
}

#[derive(Deserialize)]
struct Config {
    #[serde(rename = "Games")]
    games: Option<HashMap<String, ProductInstall>>,
}
#[derive(Deserialize)]
struct ProductInstall {
    #[serde(rename = "InstallPath", alias = "install_path")]
    install_path: Option<String>,
}

pub struct BattleNetProvider;

impl GameProvider for BattleNetProvider {
    fn name(&self) -> &'static str {
        "Battle.net"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.discover_cancellable(&AtomicBool::new(false))
    }
    fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
        let products = products();
        let mut out = Vec::new();
        let mut seen = Vec::new();
        if let Some(app_data) = std::env::var_os("APPDATA").map(PathBuf::from) {
            if let Ok(text) =
                std::fs::read_to_string(app_data.join("Battle.net").join("Battle.net.config"))
            {
                if let Ok(config) = serde_json::from_str::<Config>(&text) {
                    for (uid, install) in config.games.unwrap_or_default() {
                        if cancel.load(Ordering::Relaxed) {
                            return out;
                        }
                        let Some(path) = install
                            .install_path
                            .map(PathBuf::from)
                            .filter(|path| path.is_dir())
                        else {
                            continue;
                        };
                        let name = product_name(&products, &uid)
                            .or_else(|| {
                                path.file_name().and_then(|v| v.to_str()).map(str::to_owned)
                            })
                            .unwrap_or_default();
                        let exe = first_exe(&path, true)
                            .map(|path| path_string(&path))
                            .unwrap_or_default();
                        let dir = path_string(&path);
                        out.push(game(
                            &name,
                            "Battle.net",
                            &format!("battlenet://{}", percent_encode(&uid)),
                            &dir,
                            &exe,
                            "",
                            &format!("BNet_{uid}"),
                        ));
                        seen.push(path);
                    }
                }
            }
        }
        let mut roots = program_files()
            .into_iter()
            .flat_map(|base| [base.join("Blizzard Entertainment"), base.join("Battle.net")])
            .collect::<Vec<_>>();
        roots.extend(find_named_dirs("Blizzard Entertainment"));
        for root in roots {
            if cancel.load(Ordering::Relaxed) {
                return out;
            }
            for dir in super::common::child_dirs(&root) {
                if cancel.load(Ordering::Relaxed) {
                    return out;
                }
                if seen.iter().any(|path| {
                    path.to_string_lossy()
                        .eq_ignore_ascii_case(&dir.to_string_lossy())
                }) {
                    continue;
                }
                let name = dir.file_name().and_then(|v| v.to_str()).unwrap_or("");
                if name.is_empty()
                    || ["Battle.net", "Agent"]
                        .iter()
                        .any(|skip| name.eq_ignore_ascii_case(skip))
                {
                    continue;
                }
                let Some(exe) = first_exe(&dir, true) else {
                    continue;
                };
                // BUG-071: deterministic best match — exact title match
                // first, then longest title, then uid order. (HashMap
                // iteration order previously made this a coin flip.)
                let name_lower = name.to_ascii_lowercase();
                let matched = products
                    .iter()
                    .filter(|(_, title)| {
                        let title_lower = title.to_ascii_lowercase();
                        name_lower.contains(&title_lower) || title_lower.contains(&name_lower)
                    })
                    .max_by(|(uid_a, title_a), (uid_b, title_b)| {
                        let exact = |t: &str| t.eq_ignore_ascii_case(name) as u8;
                        exact(title_a)
                            .cmp(&exact(title_b))
                            .then_with(|| title_a.len().cmp(&title_b.len()))
                            .then_with(|| uid_b.cmp(uid_a))
                    });
                let target = matched
                    .map(|(uid, _)| format!("battlenet://{}", percent_encode(uid)))
                    .unwrap_or_else(|| path_string(&exe));
                let uid = matched
                    .map(|(uid, _)| format!("BNet_{uid}"))
                    .unwrap_or_else(|| format!("BNet_{}", NameNormalizer::normalize(name)));
                seen.push(dir.clone());
                out.push(game(
                    name,
                    "Battle.net",
                    &target,
                    &path_string(&dir),
                    &path_string(&exe),
                    "",
                    &uid,
                ));
            }
        }
        out
    }
}

fn product_name(products: &HashMap<String, String>, uid: &str) -> Option<String> {
    products
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(uid))
        .map(|(_, value)| value.clone())
}

#[cfg(test)]
mod tests {
    use super::products;

    #[test]
    fn battlenet_data_matches_product_table() {
        let products = products();
        assert_eq!(products.len(), 16);
        assert_eq!(
            products.get("wow").map(String::as_str),
            Some("World of Warcraft")
        );
        assert_eq!(products.get("pro").map(String::as_str), Some("Overwatch 2"));
        assert_eq!(products.get("fen").map(String::as_str), Some("Diablo IV"));
        assert_eq!(
            products.get("wlby").map(String::as_str),
            Some("Crash Bandicoot 4")
        );
    }
}
