//! Test-only lock-boundary hook for the artwork fail-record
//! lock (see `artwork_failcache`).

#[cfg(test)]
use std::sync::{Arc, Mutex};

/// Test-only lifecycle events for the fail-record lock, fired
/// at the actual production lock helper (attempt / acquired /
/// released) so race tests prove contention at the real
/// synchronization boundary, not at pre-call announcements.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailLockEvent {
    Attempted,
    /// A `try_lock()` on the production mutex returned
    /// WouldBlock: this thread OBSERVED the lock being held.
    Contended,
    Acquired,
    Released,
}

#[cfg(test)]
type FailLockHook = Arc<dyn Fn(FailLockEvent) + Send + Sync>;

#[cfg(test)]
static FAIL_LOCK_HOOK: Mutex<Option<FailLockHook>> = Mutex::new(None);

#[cfg(test)]
pub(crate) fn set_fail_lock_hook_for_test(hook: Option<FailLockHook>) {
    let mut guard = FAIL_LOCK_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = hook;
}

#[cfg(test)]
pub(crate) fn fire_fail_lock_hook(event: FailLockEvent) {
    let hook = FAIL_LOCK_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(hook) = hook {
        hook(event);
    }
}
