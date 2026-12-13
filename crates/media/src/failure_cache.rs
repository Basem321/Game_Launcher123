use crate::cache::write_pretty_json;
use crate::time::{format_iso_utc_ms, parse_iso_utc_ms, Clock};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const FAILURE_CACHE_SCHEMA: i32 = 2;
pub const NOT_FOUND_TTL_MS: i64 = 7 * 24 * 3_600_000;
pub const RETRYABLE_TTL_MS: i64 = 24 * 3_600_000;
pub const NOT_A_GAME_TTL_MS: i64 = 30 * 24 * 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFailureKind {
    NotFound,
    Network,
    RateLimited,
    InvalidKey,
    NotAGame,
}

impl MediaFailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "NotFound",
            Self::Network => "Network",
            Self::RateLimited => "RateLimited",
            Self::InvalidKey => "InvalidKey",
            Self::NotAGame => "NotAGame",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(raw: &str) -> Self {
        match raw.trim() {
            "NotFound" => Self::NotFound,
            "Network" => Self::Network,
            "RateLimited" => Self::RateLimited,
            "InvalidKey" => Self::InvalidKey,
            "NotAGame" => Self::NotAGame,
            // BUG-078: unknown kinds are retryable Network, never a
            // week-long NotFound block.
            _ => Self::Network,
        }
    }

    pub fn ttl_ms(self) -> i64 {
        match self {
            Self::NotFound => NOT_FOUND_TTL_MS,
            Self::NotAGame => NOT_A_GAME_TTL_MS,
            Self::Network | Self::RateLimited | Self::InvalidKey => RETRYABLE_TTL_MS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureEntry {
    pub kind: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FailureFile {
    schema: i32,
    entries: HashMap<String, FailureEntry>,
}

#[derive(Debug, Default)]
pub struct MediaFailureCache {
    entries: HashMap<String, FailureEntry>,
}

impl MediaFailureCache {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        // Tolerate a BOM-prefixed file (mirrors the library-cache
        // loader, BUG-082): legacy writers could emit one.
        let raw = raw.trim_start_matches('\u{feff}');
        let Ok(file) = serde_json::from_str::<FailureFile>(raw) else {
            return Self::default();
        };
        if file.schema != FAILURE_CACHE_SCHEMA {
            return Self::default();
        }
        // BUG-078: normalize keys to the canonical lowercase form so
        // legacy mixed-case keys match is_blocked/clear_for_game.
        Self {
            entries: file
                .entries
                .into_iter()
                .map(|(key, value)| (key.to_ascii_lowercase(), value))
                .collect(),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        // BUG-078: prune expired entries on save so the file cannot
        // grow monotonically forever.
        let now = crate::time::SystemClock.now_unix_ms();
        let entries: HashMap<String, FailureEntry> = self
            .entries
            .iter()
            .filter(|(_, entry)| {
                parse_iso_utc_ms(&entry.at).is_some_and(|at| {
                    now.saturating_sub(at) < MediaFailureKind::from_str(&entry.kind).ttl_ms()
                })
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let payload = FailureFile {
            schema: FAILURE_CACHE_SCHEMA,
            entries,
        };
        write_pretty_json(path, &payload)
    }

    pub fn record(
        &mut self,
        unique_id: &str,
        source: &str,
        kind: MediaFailureKind,
        clock: &dyn Clock,
    ) {
        let key = make_key(unique_id, source);
        self.entries.insert(
            key,
            FailureEntry {
                kind: kind.as_str().to_owned(),
                at: format_iso_utc_ms(clock.now_unix_ms()),
            },
        );
    }

    pub fn is_blocked(
        &self,
        unique_id: &str,
        source: &str,
        clock: &dyn Clock,
    ) -> Option<(MediaFailureKind, f64)> {
        let key = make_key(unique_id, source);
        let entry = self.entries.get(&key)?;
        let kind = MediaFailureKind::from_str(&entry.kind);
        let at_ms = parse_iso_utc_ms(&entry.at)?;
        // BUG-078: far-future timestamps (clock skew/corruption) must
        // not extend a block by the skew; >5min ahead is not blocked.
        let now = clock.now_unix_ms();
        if at_ms > now + 5 * 60_000 {
            return None;
        }
        let elapsed = now.saturating_sub(at_ms);
        let ttl = kind.ttl_ms();
        if elapsed < ttl {
            let remaining_hours = (ttl - elapsed) as f64 / 3_600_000.0;
            Some((kind, remaining_hours))
        } else {
            None
        }
    }

    pub fn clear_for_game(&mut self, unique_id: &str) {
        let prefix = format!("{}|", unique_id.trim().to_ascii_lowercase());
        self.entries
            .retain(|k, _| !k.to_ascii_lowercase().starts_with(&prefix));
    }

    /// Legacy migration: drop ONLY obsolete identity-gate records
    /// (source `GameIdentityGate`, or any `NotAGame`-kind entry).
    /// A missing external metadata match must never suppress a
    /// locally discovered game, so these entries must not hide
    /// library entries. Unrelated per-provider media failures
    /// (NotFound/Network/RateLimited/InvalidKey) are preserved.
    /// Returns how many entries were removed.
    pub fn remove_identity_gate_entries(&mut self) -> usize {
        let before = self.entries.len();
        self.entries.retain(|key, entry| {
            let source_suffix = key.rsplit('|').next().unwrap_or("");
            !(source_suffix.eq_ignore_ascii_case("GameIdentityGate")
                || entry.kind.eq_ignore_ascii_case("NotAGame"))
        });
        before - self.entries.len()
    }

    pub fn clear_all(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn make_key(unique_id: &str, source: &str) -> String {
    // BUG-078: canonical lowercase keys (clear_for_game already assumed
    // this form; is_blocked/record previously did not).
    format!(
        "{}|{}",
        unique_id.trim().to_ascii_lowercase(),
        source.trim().to_ascii_lowercase()
    )
}

#[cfg(test)]
#[path = "failure_cache_tests.rs"]
mod tests;
