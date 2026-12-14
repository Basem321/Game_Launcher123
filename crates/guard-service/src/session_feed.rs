//! User-session context reported by `guard-agent`.
//!
//! The agent runs in the interactive session, so it can read Core Audio sessions
//! and the foreground window; `guard-service` runs in session 0 and cannot. This
//! feed is *protective only*: the PIDs it carries are merged into the adaptive
//! exclusion inputs (`has_audio`, `is_foreground`) and are never used to target a
//! process. A report is honoured only when its pipe-derived session matches the
//! active console session and it is fresh, so a stale or foreign report cannot
//! protect anything.

use radial_ipc::session_context::sanitize_pids;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a report stays valid. The agent refreshes every few seconds.
pub const FEED_FRESH_FOR: Duration = Duration::from_secs(5);

/// The exclusion inputs a report contributes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextSnapshot {
    pub audio_pids: Vec<u32>,
    pub foreground_pid: Option<u32>,
}

#[derive(Debug, Clone)]
struct Entry {
    session_id: u32,
    snapshot: ContextSnapshot,
    received: Instant,
}

/// Shared, last-writer-wins feed of agent session context.
#[derive(Debug, Default)]
pub struct SessionFeed {
    entry: Mutex<Option<Entry>>,
}

impl SessionFeed {
    pub fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Stores one report. PIDs at or below 4 are dropped at the boundary.
    pub fn record(&self, session_id: u32, audio_pids: &[u32], foreground_pid: Option<u32>) {
        let snapshot = ContextSnapshot {
            audio_pids: sanitize_pids(audio_pids),
            foreground_pid: foreground_pid.filter(|pid| *pid > 4),
        };
        let mut guard = self
            .entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(Entry {
            session_id,
            snapshot,
            received: Instant::now(),
        });
    }

    /// Returns the inputs only for a fresh report from the active session.
    pub fn snapshot(&self, active_session: Option<u32>, now: Instant) -> Option<ContextSnapshot> {
        let active = active_session?;
        let guard = self
            .entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = guard.as_ref()?;
        if entry.session_id != active {
            return None;
        }
        if now.saturating_duration_since(entry.received) > FEED_FRESH_FOR {
            return None;
        }
        Some(entry.snapshot.clone())
    }
}

#[cfg(test)]
#[path = "session_feed_tests.rs"]
mod tests;
