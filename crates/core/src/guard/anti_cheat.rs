//! Versioned anti-cheat provider registry (pure data + path/process matching).
//! Detection is advisory for owner consent: matching games/providers are
//! refused by Lower the Ping! and never acted on by Guard unless the owner
//! explicitly opts in; nothing here can override the Guard deny list.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const REGISTRY_JSON: &str = include_str!("../../../../assets/data/anti_cheat_registry.json");
const MAX_SCAN_ENTRIES: usize = 64;
const MAX_ANCESTORS: usize = 4;

fn default_schema() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiCheatProvider {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub processes: Vec<String>,
    #[serde(default)]
    pub folder_markers: Vec<String>,
    #[serde(default)]
    pub executable_markers: Vec<String>,
    #[serde(default)]
    pub warning: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntiCheatRegistry {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub providers: Vec<AntiCheatProvider>,
}

impl AntiCheatRegistry {
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.len() > 64 * 1024 {
            return Err("anti_cheat_registry.json exceeds 64 KiB".into());
        }
        let registry: Self = serde_json::from_str(raw)
            .map_err(|error| format!("anti_cheat_registry.json is invalid: {error}"))?;
        if registry.schema != 1 {
            return Err("anti_cheat_registry.json schema is unsupported".into());
        }
        Ok(registry)
    }

    pub fn shipped() -> &'static Self {
        static REGISTRY: std::sync::OnceLock<AntiCheatRegistry> = std::sync::OnceLock::new();
        REGISTRY.get_or_init(|| {
            Self::parse(REGISTRY_JSON).unwrap_or_else(|_| {
                Self::parse(r#"{"schema":1,"providers":[]}"#).expect("fallback")
            })
        })
    }

    pub fn provider(&self, id: &str) -> Option<&AntiCheatProvider> {
        self.providers
            .iter()
            .find(|provider| provider.id.eq_ignore_ascii_case(id.trim()))
    }

    /// Providers whose known anti-cheat process stem matches `exe` (exact or
    /// prefix after stripping `.exe` and path).
    pub fn for_process(&self, exe: &str) -> Vec<&AntiCheatProvider> {
        let stem = exe_stem(exe);
        if stem.is_empty() {
            return Vec::new();
        }
        self.providers
            .iter()
            .filter(|provider| {
                provider
                    .processes
                    .iter()
                    .any(|process| process_stem(process) == stem)
            })
            .collect()
    }

    /// Providers detected from a game executable path/name or its nearby
    /// install-folder markers. Read-only directory listing, bounded.
    pub fn for_game_path(&self, exe_path: &Path) -> Vec<&AntiCheatProvider> {
        let text = exe_path.to_string_lossy().replace('\\', "/").to_lowercase();
        let stem = exe_stem(&text);
        let mut names: Vec<String> = Vec::new();
        let mut dir = exe_path.parent();
        for _ in 0..=MAX_ANCESTORS {
            let Some(current) = dir else { break };
            if let Ok(entries) = fs::read_dir(current) {
                for entry in entries.filter_map(Result::ok).take(MAX_SCAN_ENTRIES) {
                    names.push(entry.file_name().to_string_lossy().to_lowercase());
                }
            }
            dir = current.parent();
        }
        self.providers
            .iter()
            .filter(|provider| {
                let exe_hit = provider.executable_markers.iter().any(|marker| {
                    let marker = marker.to_lowercase();
                    !marker.is_empty() && (stem.contains(&marker) || text.contains(&marker))
                });
                let folder_hit = provider.folder_markers.iter().any(|marker| {
                    let marker = marker.to_lowercase();
                    !marker.is_empty()
                        && (names.iter().any(|name| name.contains(&marker))
                            || text.contains(&format!("/{marker}/"))
                            || text.ends_with(&format!("/{marker}")))
                });
                exe_hit || folder_hit
            })
            .collect()
    }

    /// Providers detected from a caller-supplied game identifier (exe name,
    /// unique id, or path). Identifier matching is intentionally conservative
    /// and only checks explicit provider markers/process names.
    pub fn for_game_identifier(&self, identifier: &str) -> Vec<&AntiCheatProvider> {
        let normalized = identifier.trim().to_lowercase().replace('\\', "/");
        let stem = exe_stem(&normalized);
        if normalized.is_empty() {
            return Vec::new();
        }
        self.providers
            .iter()
            .filter(|provider| {
                let mut markers: Vec<&str> = Vec::new();
                markers.extend(provider.executable_markers.iter().map(String::as_str));
                markers.extend(provider.folder_markers.iter().map(String::as_str));
                markers.extend(provider.processes.iter().map(String::as_str));
                markers.iter().any(|marker| {
                    let marker = marker.to_lowercase();
                    !marker.is_empty() && (stem.contains(&marker) || normalized.contains(&marker))
                })
            })
            .collect()
    }
}

/// Lowercased executable stem (path stripped, `.exe` removed).
pub fn exe_stem(exe: &str) -> String {
    let name = exe
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

fn process_stem(process: &str) -> String {
    exe_stem(process)
}

/// True when Guard must never touch this process because it matches the
/// shipped hardcoded anti-cheat deny prefixes or the registry process list.
pub fn is_protected_anti_cheat_process(exe: &str) -> bool {
    !AntiCheatRegistry::shipped().for_process(exe).is_empty()
}

#[cfg(test)]
#[path = "anti_cheat_tests.rs"]
mod tests;
