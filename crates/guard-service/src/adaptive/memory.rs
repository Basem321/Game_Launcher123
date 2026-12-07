//! Per-executable conviction/innocence memory stored under
//! `%ProgramData%\RadialGuard\adaptive_memory.json`.

use super::constants::{
    INNOCENT_EXPIRY_SECS, MEMORY_MAX_ENTRIES, SCORE_CONVICTION_BONUS, SCORE_INNOCENT_PENALTY,
};
use radial_core::guard::ProtectedList;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveMemory {
    #[serde(default)]
    pub entries: Vec<MemoryEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub exe: String,
    /// Stable hash of the normalized full path (never the raw path).
    pub path_hash: String,
    #[serde(default)]
    pub convictions: u32,
    #[serde(default)]
    pub innocence: u32,
    #[serde(default)]
    pub last_seen_unix_s: u64,
    #[serde(default)]
    pub innocent_until_unix_s: u64,
}

/// FNV-1a 64-bit hash rendered as 16 lowercase hex characters.
pub fn path_hash(path: &str) -> String {
    let normalized = ProtectedList::normalize_path(path);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in normalized.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

impl AdaptiveMemory {
    pub fn lookup(&self, exe: &str, path: &str) -> Option<&MemoryEntry> {
        let stem = ProtectedList::normalize_name(exe);
        let hash = path_hash(path);
        self.entries
            .iter()
            .find(|entry| entry.exe == stem && entry.path_hash == hash)
    }

    pub fn is_innocent(&self, exe: &str, path: &str, now_unix_s: u64) -> bool {
        self.lookup(exe, path)
            .is_some_and(|entry| entry.innocent_until_unix_s > now_unix_s)
    }

    /// Prior-session score contribution. Convictions are capped so a single
    /// executable cannot dominate the ranking forever.
    pub fn score_bonus(&self, exe: &str, path: &str, now_unix_s: u64) -> i64 {
        let Some(entry) = self.lookup(exe, path) else {
            return 0;
        };
        let convictions = i64::from(entry.convictions.min(5));
        let innocent = if entry.innocent_until_unix_s > now_unix_s {
            SCORE_INNOCENT_PENALTY
        } else {
            0
        };
        convictions * SCORE_CONVICTION_BONUS - innocent
    }

    fn entry_mut(&mut self, exe: &str, path: &str) -> &mut MemoryEntry {
        let stem = ProtectedList::normalize_name(exe);
        let hash = path_hash(path);
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.exe == stem && entry.path_hash == hash)
        {
            return &mut self.entries[index];
        }
        self.entries.push(MemoryEntry {
            exe: stem,
            path_hash: hash,
            convictions: 0,
            innocence: 0,
            last_seen_unix_s: 0,
            innocent_until_unix_s: 0,
        });
        self.entries.last_mut().expect("entry was just pushed")
    }

    pub fn record_conviction(&mut self, exe: &str, path: &str, now_unix_s: u64) {
        let entry = self.entry_mut(exe, path);
        entry.convictions = entry.convictions.saturating_add(1);
        entry.innocence = 0;
        entry.innocent_until_unix_s = 0;
        entry.last_seen_unix_s = now_unix_s;
    }

    /// Innocence expires so a changed application is retried later.
    pub fn record_innocence(&mut self, exe: &str, path: &str, now_unix_s: u64) {
        let entry = self.entry_mut(exe, path);
        entry.innocence = entry.innocence.saturating_add(1);
        entry.innocent_until_unix_s = now_unix_s.saturating_add(INNOCENT_EXPIRY_SECS);
        entry.last_seen_unix_s = now_unix_s;
    }

    /// Keeps the newest [`MEMORY_MAX_ENTRIES`] entries.
    pub fn prune(&mut self) {
        self.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.last_seen_unix_s));
        self.entries.truncate(MEMORY_MAX_ENTRIES);
    }

    /// Missing file starts empty; a corrupt file starts empty with a warning.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<Self>(&raw) {
                Ok(memory) => (memory, None),
                Err(error) => (
                    Self::default(),
                    Some(format!(
                        "adaptive memory ignored: corrupt file ({error}); starting empty"
                    )),
                ),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(error) => (
                Self::default(),
                Some(format!(
                    "adaptive memory ignored: read failed ({error}); starting empty"
                )),
            ),
        }
    }

    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        self.prune();
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::paths::write_atomic_fsync(path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_hash_is_stable_case_insensitive_and_path_normalized() {
        assert_eq!(
            path_hash(r"C:\Tools\Sync\sync.exe"),
            path_hash("c:/tools/sync/sync.exe")
        );
        assert_ne!(path_hash(r"C:\A\sync.exe"), path_hash(r"C:\B\sync.exe"));
        assert_eq!(path_hash(r"C:\A\sync.exe").len(), 16);
    }

    #[test]
    fn convictions_raise_score_and_innocence_expires() {
        let mut memory = AdaptiveMemory::default();
        let path = r"C:\Tools\Sync\sync.exe";
        assert_eq!(memory.score_bonus("sync.exe", path, 100), 0);

        memory.record_conviction("sync.exe", path, 100);
        assert!(memory.score_bonus("sync.exe", path, 100) > 0);

        memory.record_innocence("sync.exe", path, 200);
        assert!(memory.is_innocent("sync.exe", path, 200));
        assert!(!memory.is_innocent("sync.exe", path, 200 + INNOCENT_EXPIRY_SECS));
        assert!(memory.score_bonus("sync.exe", path, 200) < 500);
    }

    #[test]
    fn memory_is_capped_and_pruned_to_newest_entries() {
        let mut memory = AdaptiveMemory::default();
        for i in 0..(MEMORY_MAX_ENTRIES + 10) {
            memory.record_conviction(
                &format!("app{i}.exe"),
                &format!(r"C:\Apps\app{i}.exe"),
                i as u64,
            );
        }
        memory.prune();
        assert_eq!(memory.entries.len(), MEMORY_MAX_ENTRIES);
        assert_eq!(
            memory.entries[0].exe,
            format!("app{}", MEMORY_MAX_ENTRIES + 9)
        );
    }

    #[test]
    fn corrupt_memory_starts_empty_with_warning() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/adaptive-memory");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("adaptive_memory.json");
        std::fs::write(&path, b"{broken").unwrap();
        let (memory, warning) = AdaptiveMemory::load(&path);
        assert!(memory.entries.is_empty());
        assert!(warning.unwrap().contains("corrupt"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
