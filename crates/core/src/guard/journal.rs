//! Crash-recovery journal model persisted with fsync before any OS mutation.

use serde::{Deserialize, Serialize};

/// Original Windows service startup type recorded prior to disabling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStartKind {
    Boot,
    System,
    Auto,
    DelayedAuto,
    Demand,
    Disabled,
}

/// Active game metadata stored in the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRef {
    #[serde(default)]
    pub pid: Option<u32>,
    pub exe: String,
}

/// Lifecycle state of an active Guard session journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalState {
    Open,
    RolledBack,
}

/// Single reversible OS mutation recorded in `journal.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JournalChange {
    Service {
        name: String,
        original_start: ServiceStartKind,
        was_running: bool,
    },
    Registry {
        key: String,
        value: String,
        original: Option<u32>,
        #[serde(default)]
        key_created: bool,
    },
    ProcessSuspended {
        pid: u32,
        exe: String,
        start_time: u64,
        #[serde(default)]
        action_id: String,
    },
    QosPolicy {
        name: String,
        #[serde(default)]
        action_id: String,
    },
    /// Measurement-gated `TcpAckFrequency` write under the active interface.
    TuningRegistry {
        key: String,
        value: String,
        original: Option<u32>,
        #[serde(default)]
        action_id: String,
    },
    /// Measurement-gated AC core-parking change via `powercfg`.
    CoreParking {
        original: Option<u32>,
        #[serde(default)]
        action_id: String,
    },
}

/// Crash-safe session journal matching Master Plan Section 6.4.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub schema: u32,
    pub session_id: String,
    pub started_utc: String,
    pub profile: String,
    pub game: GameRef,
    pub state: JournalState,
    pub changes: Vec<JournalChange>,
}

impl Journal {
    /// Creates a new empty open journal for a Guard activation session.
    pub fn new(session_id: String, started_utc: String, profile: String, game: GameRef) -> Self {
        Self {
            schema: 1,
            session_id,
            started_utc,
            profile,
            game,
            state: JournalState::Open,
            changes: Vec::new(),
        }
    }

    /// Returns recorded changes in reverse (LIFO) order for safe rollback.
    pub fn rollback_order(&self) -> impl Iterator<Item = &JournalChange> {
        self.changes.iter().rev()
    }

    /// Applies rollback in LIFO order and keeps failed changes for a later retry.
    pub fn rollback_with<F>(&mut self, mut restore: F) -> Vec<String>
    where
        F: FnMut(&JournalChange) -> Result<(), String>,
    {
        let mut remaining = Vec::new();
        let mut errors = Vec::new();
        for change in self.rollback_order() {
            if let Err(error) = restore(change) {
                errors.push(error);
                remaining.push(change.clone());
            }
        }
        // `remaining` was collected in rollback order; store it in application
        // order so the next `rollback_order` pass retries LIFO rather than FIFO.
        remaining.reverse();
        self.changes = remaining;
        self.state = if errors.is_empty() {
            JournalState::RolledBack
        } else {
            JournalState::Open
        };
        errors
    }
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
