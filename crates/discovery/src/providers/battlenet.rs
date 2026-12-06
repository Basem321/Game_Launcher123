use super::common::{find_named_dirs, first_exe, game, path_string, program_files};
use super::GameProvider;
use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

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
        let products = products();
        let mut out = Vec::new();
        let mut seen = Vec::new();
        if let Some(app_data) = std::env::var_os("APPDATA").map(PathBuf::from) {
            if let Ok(text) =
                std::fs::read_to_string(app_data.join("Battle.net").join("Battle.net.config"))
            {
                if let Ok(config) = serde_json::from_str::<Config>(&text) {
                    for (uid, install) in config.games.unwrap_or_default() {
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
                            &format!("battlenet://{uid}"),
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
            for dir in super::common::child_dirs(&root) {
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
                let matched = products.iter().find(|(_, title)| {
                    name.to_ascii_lowercase()
                        .contains(&title.to_ascii_lowercase())
                        || title
                            .to_ascii_lowercase()
                            .contains(&name.to_ascii_lowercase())
                });
                let target = matched
                    .map(|(uid, _)| format!("battlenet://{uid}"))
                    .unwrap_or_else(|| path_string(&exe));
                let uid = matched
                    .map(|(uid, _)| format!("BNet_{uid}"))
                    .unwrap_or_else(|| format!("BNet_{}", NameNormalizer::normalize(name)));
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
    fn battlenet_data_matches_csharp_product_table() {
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
