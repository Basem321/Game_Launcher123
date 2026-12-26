//! Retry/recheck bookkeeping for non-manual card posters.
//!
//! Stored in `<stem>.poster-retry.json` beside the sidecar (never inside
//! `<stem>.json`, so poster writes never clobber retry timing). A lower-tier
//! poster produced after failed fetches stays retryable using the existing
//! `artwork_queue` backoff (2 / 5 / 15 min, capped at 1h). Automatic retries
//! only run once the backoff window has elapsed (at most one per render
//! call), never in a loop. Rescan marks a one-shot full recheck.

use crate::artwork_commands::cache;
use crate::artwork_queue::{is_backing_off, next_retry_at_ms, RetryKind};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) const POLICY_VERSION: u32 = 2;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct RetryState {
    pub policy_version: u32,
    pub fetch_failed: bool,
    pub attempts: u32,
    pub next_retry_at_ms: u64,
    pub force_full_recheck: bool,
}

fn retry_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.poster-retry.json"))
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn read_state(dir: &Path, stem: &str) -> RetryState {
    std::fs::read_to_string(retry_path(dir, stem))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn write_state(dir: &Path, stem: &str, state: &RetryState) {
    if let Ok(bytes) = serde_json::to_vec(state) {
        let _ = crate::json_store::write_atomic(&retry_path(dir, stem), &bytes);
    }
}

/// "Rescan game": next artwork resolution rechecks all tiers immediately,
/// without removing the current sidecar or thumbnail first.
pub(crate) fn mark_full_recheck(dir: &Path, stem: &str) {
    let mut s = read_state(dir, stem);
    s.force_full_recheck = true;
    s.attempts = 0;
    s.next_retry_at_ms = 0;
    write_state(dir, stem, &s);
}

fn needs_policy_recheck(s: &cache::ArtworkSidecar) -> bool {
    !s.manual && (s.provider == "Recovered" || s.tier >= 4 || (s.tier == 0 && s.is_landscape))
}

pub(crate) fn auto_recheck_due_for(
    s: &cache::ArtworkSidecar,
    state: &RetryState,
    now_ms: u64,
) -> bool {
    if s.manual {
        return false;
    }
    if state.force_full_recheck {
        return true;
    }
    // Posters already saved on users' machines before this policy get one recheck.
    if state.policy_version < POLICY_VERSION && needs_policy_recheck(s) {
        return true;
    }
    state.fetch_failed && !is_backing_off(state.next_retry_at_ms, now_ms)
}

pub(crate) fn auto_recheck_due(dir: &Path, stem: &str, now_ms: u64) -> bool {
    cache::read_sidecar(dir, stem)
        .is_some_and(|s| auto_recheck_due_for(&s, &read_state(dir, stem), now_ms))
}

pub(crate) fn record_success(dir: &Path, stem: &str) {
    write_state(
        dir,
        stem,
        &RetryState {
            policy_version: POLICY_VERSION,
            ..Default::default()
        },
    );
}

pub(crate) fn record_keep_old(dir: &Path, stem: &str, fetch_failed: bool) {
    let prev = read_state(dir, stem);
    let attempts = prev.attempts.saturating_add(1).min(32);
    write_state(
        dir,
        stem,
        &RetryState {
            policy_version: POLICY_VERSION,
            fetch_failed: fetch_failed || prev.fetch_failed,
            attempts,
            next_retry_at_ms: next_retry_at_ms(now_ms(), attempts, RetryKind::Network, None),
            force_full_recheck: false,
        },
    );
}

pub(crate) fn record_built(dir: &Path, stem: &str, tier: u8, fetch_failed: bool) {
    let retryable = fetch_failed && tier >= 4;
    let prev = read_state(dir, stem);
    let attempts = if retryable { prev.attempts.max(1) } else { 0 };
    write_state(
        dir,
        stem,
        &RetryState {
            policy_version: POLICY_VERSION,
            fetch_failed: retryable,
            attempts,
            next_retry_at_ms: if retryable {
                next_retry_at_ms(now_ms(), attempts, RetryKind::Network, None)
            } else {
                0
            },
            force_full_recheck: false,
        },
    );
}

pub(crate) fn current_tier_of(s: &cache::ArtworkSidecar) -> u8 {
    match s.tier {
        1..=6 => s.tier,
        _ if s.is_landscape => 5,
        _ => 2,
    }
}

/// Tiers to try on a recheck: `upgrade` tries only tiers better than the
/// current one; full rescan also re-checks the same portrait/built tier without
/// ever replacing working art with a weaker tier. Transitional `Recovered`
/// entries try every verified tier 2..5 (never tier 6).
pub(crate) fn tiers_to_try(cur: u8, full_recheck: bool, transitional: bool) -> Vec<u8> {
    (2u8..=5)
        .filter(|t| transitional || *t < cur || (full_recheck && *t <= cur))
        .collect()
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn tiers_to_try_orders_and_backoff_state_roundtrip() {
        assert_eq!(tiers_to_try(6, false, false), vec![2, 3, 4, 5]);
        assert_eq!(tiers_to_try(5, false, false), vec![2, 3, 4]);
        assert_eq!(tiers_to_try(3, false, false), vec![2]);
        assert_eq!(tiers_to_try(2, false, false), Vec::<u8>::new());
        assert_eq!(tiers_to_try(2, true, false), vec![2]);
        assert_eq!(tiers_to_try(2, false, true), vec![2, 3, 4, 5]);
        let dir = std::env::temp_dir().join(format!("radial-retry-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        mark_full_recheck(&dir, "st");
        assert!(auto_recheck_due_for(
            &cache::ArtworkSidecar {
                match_key: "steam:1".into(),
                original_file: "a.jpg".into(),
                version: 3,
                source_url: String::new(),
                manual: false,
                width: 0,
                height: 0,
                artwork_type: String::new(),
                provider: "Designed".into(),
                tier: 6,
                origin: "icon".into(),
                logo_file: String::new(),
                dominant_color: String::new(),
                inherited_from: String::new(),
                is_landscape: false,
            },
            &read_state(&dir, "st"),
            now_ms(),
        ));
        record_success(&dir, "st");
        assert!(!read_state(&dir, "st").fetch_failed);
        assert!(!read_state(&dir, "st").force_full_recheck);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
