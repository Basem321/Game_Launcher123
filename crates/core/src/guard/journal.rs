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
    },
    QosPolicy {
        name: String,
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
mod tests {
    use super::*;

    #[test]
    fn journal_round_trips_and_reverses_for_rollback() {
        let mut j = Journal::new(
            "sess-1".into(),
            "2026-11-27T12:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(4120),
                exe: "game.exe".into(),
            },
        );
        j.changes.push(JournalChange::Service {
            name: "BITS".into(),
            original_start: ServiceStartKind::DelayedAuto,
            was_running: true,
        });
        j.changes.push(JournalChange::Registry {
            key: r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization".into(),
            value: "DODownloadMode".into(),
            original: None,
            key_created: true,
        });
        j.changes.push(JournalChange::ProcessSuspended {
            pid: 5100,
            exe: "OneDrive.exe".into(),
            start_time: 1337000000,
        });
        j.changes.push(JournalChange::QosPolicy {
            name: "RG_Throttle_steamwebhelper".into(),
        });

        let json = serde_json::to_string_pretty(&j).unwrap();
        let back: Journal = serde_json::from_str(&json).unwrap();
        assert_eq!(back, j);

        let rev: Vec<_> = back.rollback_order().collect();
        assert!(matches!(rev[0], JournalChange::QosPolicy { .. }));
        assert!(matches!(rev[1], JournalChange::ProcessSuspended { .. }));
        assert!(matches!(rev[2], JournalChange::Registry { .. }));
        assert!(matches!(rev[3], JournalChange::Service { .. }));
    }

    #[test]
    fn failed_rollback_retains_only_failed_changes_in_retryable_state() {
        let mut j = Journal::new(
            "sess-2".into(),
            "2026-11-27T12:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(4120),
                exe: "game.exe".into(),
            },
        );
        j.changes.push(JournalChange::Service {
            name: "BITS".into(),
            original_start: ServiceStartKind::Auto,
            was_running: true,
        });
        j.changes.push(JournalChange::QosPolicy {
            name: "RG_Throttle_example".into(),
        });

        let mut restored = Vec::new();
        let errors = j.rollback_with(|change| {
            restored.push(change.clone());
            if matches!(change, JournalChange::QosPolicy { .. }) {
                Err("QoS restore failed".into())
            } else {
                Ok(())
            }
        });

        assert_eq!(restored.len(), 2);
        assert!(matches!(restored[0], JournalChange::QosPolicy { .. }));
        assert_eq!(errors, ["QoS restore failed"]);
        assert_eq!(j.state, JournalState::Open);
        assert_eq!(j.changes.len(), 1);
        assert!(matches!(j.changes[0], JournalChange::QosPolicy { .. }));
    }

    #[test]
    fn failed_rollback_retries_in_lifo_order_not_fifo() {
        let mut j = Journal::new(
            "sess-3".into(),
            "2026-11-27T12:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(4120),
                exe: "game.exe".into(),
            },
        );
        j.changes.push(JournalChange::Registry {
            key: "HKLM\\A".into(),
            value: "First".into(),
            original: Some(1),
            key_created: false,
        });
        j.changes.push(JournalChange::Registry {
            key: "HKLM\\B".into(),
            value: "Second".into(),
            original: Some(2),
            key_created: false,
        });

        let mut first_pass = Vec::new();
        j.rollback_with(|change| {
            first_pass.push(change.clone());
            Err("transient".into())
        });
        assert!(
            matches!(first_pass[0], JournalChange::Registry { ref value, .. } if value == "Second")
        );
        assert!(
            matches!(first_pass[1], JournalChange::Registry { ref value, .. } if value == "First")
        );

        let mut retry_pass = Vec::new();
        j.rollback_with(|change| {
            retry_pass.push(change.clone());
            Ok(())
        });
        assert!(
            matches!(retry_pass[0], JournalChange::Registry { ref value, .. } if value == "Second")
        );
        assert!(
            matches!(retry_pass[1], JournalChange::Registry { ref value, .. } if value == "First")
        );
        assert!(j.changes.is_empty());
    }

    #[test]
    fn legacy_registry_journal_without_key_created_deserializes_as_false() {
        let legacy = r#"{
            "schema": 1,
            "session_id": "sess-legacy",
            "started_utc": "2026-11-27T12:00:00Z",
            "profile": "balanced",
            "game": { "pid": 4120, "exe": "game.exe" },
            "state": "open",
            "changes": [
                {
                    "type": "registry",
                    "key": "SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization",
                    "value": "DODownloadMode",
                    "original": null
                }
            ]
        }"#;
        let parsed: Journal = serde_json::from_str(legacy).unwrap();
        assert!(matches!(
            parsed.changes.as_slice(),
            [JournalChange::Registry {
                original: None,
                key_created: false,
                ..
            }]
        ));
    }
}
