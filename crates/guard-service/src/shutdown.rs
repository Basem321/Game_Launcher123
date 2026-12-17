//! Bounded thread joins used during service shutdown.

use std::thread;
use std::time::Duration;

/// Joins a thread with an upper bound (BUG-002). On timeout the handle is
/// dropped and shutdown proceeds; the process is exiting regardless, and
/// the on-disk journal preserves any recovery still needed.
pub(super) fn join_with_timeout(handle: thread::JoinHandle<()>, timeout: Duration) -> bool {
    let deadline = std::time::Instant::now() + timeout;
    while !handle.is_finished() && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    if handle.is_finished() {
        let _ = handle.join();
        true
    } else {
        false
    }
}
