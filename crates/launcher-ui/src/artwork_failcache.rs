//! Artwork negative-cache records, made atomic against credential
//! invalidation.
//!
//! `FAIL_RECORD_LOCK` serializes the two operations that must
//! never interleave: a guarded failure-record write (revision
//! check plus file write) and an invalidation (revision bump plus
//! record removal). Without the lock an in-flight request could
//! pass the revision check, lose the race to a credential change
//! that bumps the revision and deletes old records, and then
//! write its stale record after the deletion, resurrecting it
//! under the new configuration.
//!
//! Credential snapshots are captured under the same lock (see
//! `capture_credentials_snapshot`), so a request's revision always
//! corresponds to a configuration snapshot that is at least as old
//! as the credentials it actually uses: the only possible skew is
//! (new credentials, old revision), whose guarded write is safely
//! suppressed by the revision mismatch. Positive artwork files are
//! never touched here, and records contain only a timestamp, a
//! key-presence boolean, and the plain generation counter —
//! never credential material. The generation check (not just
//! file deletion) decides validity, so a record whose deletion
//! failed during invalidation is still logically dead.

use std::path::Path;
#[cfg(test)]
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Negative-cache TTL: a game whose every artwork source failed is
/// not retried against the network for 24h (per-session frontend
/// dedup already covers in-session repeats). A change in key
/// availability (user adds/removes the optional SGDB key) voids
/// the record immediately.
const FAIL_TTL_MS: u64 = 24 * 3600 * 1000;

static FAIL_RECORD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub(super) fn fail_record_lock() -> &'static Mutex<()> {
    FAIL_RECORD_LOCK.get_or_init(|| Mutex::new(()))
}

/// RAII handle for the artwork configuration lock. The inner
/// guard is explicitly taken/dropped BEFORE the test
/// `Released` event fires, so the event never precedes the
/// actual unlock.
pub(crate) struct ArtworkConfigGuard<'a>(Option<MutexGuard<'a, ()>>);

impl Drop for ArtworkConfigGuard<'_> {
    fn drop(&mut self) {
        drop(self.0.take());
        #[cfg(test)]
        lockhook::fire_fail_lock_hook(FailLockEvent::Released);
    }
}

#[path = "artwork_lockhook.rs"]
mod lockhook;

#[cfg(test)]
pub(crate) use lockhook::{set_fail_lock_hook_for_test, FailLockEvent};

/// Acquire the artwork configuration lock. Holders must not call
/// the locking `clear_*`/`write_fail_record_guarded` functions
/// (use the `_locked` variants) or the lock deadlocks.
pub(crate) fn lock_artwork_config() -> ArtworkConfigGuard<'static> {
    #[cfg(test)]
    {
        lockhook::fire_fail_lock_hook(FailLockEvent::Attempted);
        // Probe the REAL production mutex first: success takes
        // the normal fast path; WouldBlock proves this thread
        // observed the lock held (Contended), then blocks.
        match fail_record_lock().try_lock() {
            Ok(guard) => {
                lockhook::fire_fail_lock_hook(FailLockEvent::Acquired);
                return ArtworkConfigGuard(Some(guard));
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                lockhook::fire_fail_lock_hook(FailLockEvent::Contended);
            }
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                lockhook::fire_fail_lock_hook(FailLockEvent::Acquired);
                return ArtworkConfigGuard(Some(poisoned.into_inner()));
            }
        }
    }
    let guard = fail_record_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    #[cfg(test)]
    lockhook::fire_fail_lock_hook(FailLockEvent::Acquired);
    ArtworkConfigGuard(Some(guard))
}

pub(crate) fn should_skip_retry(
    failed_at_ms: u64,
    had_sgdb_key_then: bool,
    has_sgdb_key_now: bool,
    now_ms: u64,
) -> bool {
    failed_at_ms > 0
        && now_ms >= failed_at_ms
        && now_ms - failed_at_ms < FAIL_TTL_MS
        && had_sgdb_key_then == has_sgdb_key_now
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `(failed_at_ms, had_sgdb_key, generation)`. Records without a
/// generation (written by older builds) parse as `None`: treated
/// as absent rather than trusted under an unknown generation.
pub(crate) fn read_fail_record(dir: &Path, stem: &str) -> Option<(u64, bool, u64)> {
    let raw = std::fs::read_to_string(dir.join(format!("{stem}.fail.json"))).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    Some((
        value.get("atMs")?.as_u64()?,
        value.get("hadSgdbKey")?.as_bool()?,
        value.get("gen")?.as_u64()?,
    ))
}

/// Whether a stored record may suppress retries for a request
/// running under `revision`: generation must match exactly (a
/// record whose deletion failed during invalidation still fails
/// this check) AND the 24h/key-presence TTL rules must pass.
pub(crate) fn fail_record_blocks_retry(
    dir: &Path,
    stem: &str,
    revision: u64,
    has_sgdb_key: bool,
) -> bool {
    let Some((failed_at, had_key, generation)) = read_fail_record(dir, stem) else {
        return false;
    };
    generation == revision && should_skip_retry(failed_at, had_key, has_sgdb_key, now_ms())
}

/// Provider-configuration revision/generation, bumped whenever
/// negative records are invalidated (credential save/clear, Fix
/// Match, Rescan Media). In-flight artwork requests capture it
/// together with their credential snapshot (see below) and
/// refuse to write a failure record if it changed meanwhile.
/// The current value is also persisted (see `GEN_FILE`) so
/// generation checks stay correct across restarts: records
/// written under the last persisted generation remain valid
/// (subject to TTL) until the next invalidation. This is a plain
/// counter — it never derives from secret material.
const GEN_FILE: &str = "negcache.gen";
static CONFIG_REVISION: OnceLock<std::sync::atomic::AtomicU64> = OnceLock::new();

fn revision_cell() -> &'static std::sync::atomic::AtomicU64 {
    CONFIG_REVISION
        .get_or_init(|| std::sync::atomic::AtomicU64::new(persisted_default_generation()))
}

fn persisted_default_generation() -> u64 {
    let path = crate::launcher_settings::data_dir()
        .join("artwork")
        .join(GEN_FILE);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

pub(crate) fn artwork_config_revision() -> u64 {
    revision_cell().load(std::sync::atomic::Ordering::Relaxed)
}

fn bump_artwork_config_revision_locked(dir: &Path) {
    let next = revision_cell().fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    // Best-effort ATOMIC persistence of the new generation BEFORE
    // record deletions (tmp write + rename, so a crash mid-write
    // cannot leave a torn generation file): if a deletion then
    // fails, the generation check alone keeps the stale record
    // logically invalid in this process, and the persisted file
    // keeps it invalid after a restart. Residual limitation: if
    // BOTH this persist and the deletions fail in the same
    // invalidation (compound disk failure), a stale record could
    // become generation-valid again after restart — in-process
    // it stays invalid via the bumped counter.
    let _ = std::fs::create_dir_all(dir);
    let tmp = dir.join(format!(".{GEN_FILE}.tmp-{}", std::process::id()));
    if std::fs::write(&tmp, next.to_string()).is_ok()
        && std::fs::rename(&tmp, dir.join(GEN_FILE)).is_err()
    {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Capture the credential snapshot and configuration revision
/// atomically: both are read while holding `FAIL_RECORD_LOCK`,
/// the same lock invalidation holds while bumping the revision
/// and deleting records. A credential save holds the lock across
/// the settings write and the invalidation, so the returned pair
/// can never be (old credentials, new revision).
pub(crate) fn capture_credentials_snapshot() -> (radial_media::models::MediaCredentials, u64) {
    let _guard = lock_artwork_config();
    let credentials = crate::media_commands::media_credentials::load_media_credentials();
    let revision = artwork_config_revision();
    (credentials, revision)
}

#[cfg(test)]
type FailWriteHook = Arc<dyn Fn(&Path) + Send + Sync>;

#[cfg(test)]
static FAIL_WRITE_HOOK: Mutex<Option<FailWriteHook>> = Mutex::new(None);

/// Test-only hook invoked inside `write_fail_record_guarded`
/// after the revision check passes and before the file write,
/// while the lock is held. Receives the target dir so tests can
/// pause ONLY their own writes (the hook is process-global;
/// parallel tests' guarded writes must never be paused or
/// counted). Lets deterministic race tests force an
/// invalidation attempt to overlap the guarded write.
#[cfg(test)]
pub(crate) fn set_fail_write_hook_for_test(hook: Option<FailWriteHook>) {
    let mut guard = FAIL_WRITE_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = hook;
}

/// Write a negative record only if the configuration revision is
/// still the one the (possibly slow) request started under. The
/// revision comparison and the file write happen atomically under
/// `FAIL_RECORD_LOCK`, so an invalidation can never slip between
/// them. Returns whether the record was written.
pub(crate) fn write_fail_record_guarded(
    dir: &Path,
    stem: &str,
    had_sgdb_key: bool,
    start_revision: u64,
) -> bool {
    let _guard = lock_artwork_config();
    if artwork_config_revision() != start_revision {
        return false;
    }
    #[cfg(test)]
    {
        let hook = FAIL_WRITE_HOOK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook(dir);
        }
    }
    write_fail_record(dir, stem, had_sgdb_key);
    true
}

/// Delete every artwork negative-cache record in `dir`. Called
/// when provider credentials are saved/changed/cleared and on
/// manual Fix Match / media rescan, so a corrected key (invalid →
/// valid, valid → different valid, or removed) retries artwork
/// immediately instead of waiting out the 24h TTL. Positive
/// artwork files and sidecars are NOT touched. The revision bump
/// and the deletions are atomic under `FAIL_RECORD_LOCK`.
/// Returns the number of records removed. (Production credential
/// saves hold the lock themselves and call the `_locked` variant;
/// this locking entry point serves tests and non-atomic callers.)
#[cfg(test)]
pub(crate) fn clear_artwork_fail_records(dir: &Path) -> usize {
    let _guard = lock_artwork_config();
    clear_artwork_fail_records_locked(dir)
}

/// Variant of `clear_artwork_fail_records` for callers already
/// holding `lock_artwork_config()` (credential saves, which hold
/// the lock across the settings write and this invalidation).
pub(crate) fn clear_artwork_fail_records_locked(dir: &Path) -> usize {
    bump_artwork_config_revision_locked(dir);
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".fail.json") && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Clear one game's negative record (Fix Match / Rescan Media).
/// Atomic under `FAIL_RECORD_LOCK`, like the full clear.
pub(crate) fn clear_artwork_fail_record(dir: &Path, stem: &str) {
    let _guard = lock_artwork_config();
    bump_artwork_config_revision_locked(dir);
    let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
}

pub(crate) fn write_fail_record(dir: &Path, stem: &str, had_sgdb_key: bool) {
    let record = serde_json::json!({
        "atMs": now_ms(),
        "gen": artwork_config_revision(),
        "hadSgdbKey": had_sgdb_key,
    });
    let _ = std::fs::write(dir.join(format!("{stem}.fail.json")), record.to_string());
}
