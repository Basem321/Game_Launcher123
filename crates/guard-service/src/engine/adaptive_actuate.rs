//! Journal-before-mutation actuation for adaptive commands, plus immediate
//! rollback and action-scoped early restore.

use super::*;
use crate::adaptive::constants::{TCP_ACK_KEY_PREFIX, TCP_ACK_VALUE};
use crate::adaptive::tuning;
use crate::adaptive::AdaptiveCommand;

impl GuardEngine {
    pub(super) fn apply_adaptive_command(&mut self, command: AdaptiveCommand) -> (String, bool) {
        let action_id = command.action_id().to_string();
        let ok = match command {
            AdaptiveCommand::Throttle {
                action_id,
                exe,
                kbps,
                identity,
                tcp_only,
            } => {
                if let Some(identity) = &identity {
                    if process::verify_identity(identity.pid, identity.start_time, &identity.path)
                        .is_err()
                    {
                        log_msg(
                            &self.paths.log_file,
                            &format!("adaptive throttle identity check failed for {action_id}"),
                        );
                        return (action_id, false);
                    }
                }
                let name = adaptive_policy_name(&action_id);
                let change = JournalChange::QosPolicy {
                    name: name.clone(),
                    action_id,
                };
                self.journal_and_apply(change, || {
                    qos::apply_adaptive_policy(&name, &exe, Some(kbps), None, tcp_only)
                })
            }
            AdaptiveCommand::Dscp {
                action_id,
                exe,
                dscp,
                identity,
            } => {
                if let Some(identity) = &identity {
                    if process::verify_identity(identity.pid, identity.start_time, &identity.path)
                        .is_err()
                    {
                        log_msg(
                            &self.paths.log_file,
                            &format!("adaptive DSCP identity check failed for {action_id}"),
                        );
                        return (action_id, false);
                    }
                }
                let name = adaptive_policy_name(&action_id);
                let change = JournalChange::QosPolicy {
                    name: name.clone(),
                    action_id,
                };
                self.journal_and_apply(change, || {
                    qos::apply_adaptive_policy(&name, &exe, None, Some(dscp), false)
                })
            }
            AdaptiveCommand::Suspend {
                action_id,
                pid,
                exe,
                start_time,
            } => {
                let path = match process::process_image_path(pid) {
                    Some(path) => path,
                    None => return (action_id, false),
                };
                if process::verify_identity(pid, start_time, &path).is_err() {
                    return (action_id, false);
                }
                let change = JournalChange::ProcessSuspended {
                    pid,
                    exe: exe.clone(),
                    start_time,
                    action_id,
                };
                self.journal_and_apply(change, || {
                    process::suspend_pid(pid, &exe, start_time).map(|_| ())
                })
            }
            AdaptiveCommand::Restore { action_id } => {
                let ok = self.restore_adaptive_action(&action_id);
                return (action_id, ok);
            }
            AdaptiveCommand::TuningTcpAck {
                action_id,
                interface,
                value,
            } => {
                let key = format!("{TCP_ACK_KEY_PREFIX}{interface}");
                if !tuning::tcp_ack_allowlisted(&key, TCP_ACK_VALUE) {
                    return (action_id, false);
                }
                let original = match registry::read_hklm_dword(&key, TCP_ACK_VALUE) {
                    Ok(original) => original,
                    Err(_) => return (action_id, false),
                };
                let change = JournalChange::TuningRegistry {
                    key: key.clone(),
                    value: TCP_ACK_VALUE.into(),
                    original,
                    action_id,
                };
                self.journal_and_apply(change, || {
                    registry::set_or_restore_hklm_dword(&key, TCP_ACK_VALUE, Some(value), false)
                })
            }
            AdaptiveCommand::TuningCoreParking { action_id, value } => {
                let original = match power::read_core_parking_ac() {
                    Ok(original) => original,
                    Err(_) => return (action_id, false),
                };
                let change = JournalChange::CoreParking {
                    original,
                    action_id,
                };
                self.journal_and_apply(change, || power::write_core_parking_ac(value).map(|_| ()))
            }
        };
        (action_id, ok)
    }

    /// Journals a change with fsync, then mutates. A failed mutation is
    /// immediately reversed; the journal entry is dropped only after restore.
    fn journal_and_apply<F>(&mut self, change: JournalChange, apply: F) -> bool
    where
        F: FnOnce() -> Result<(), String>,
    {
        let Some(mut journal) = self.active_journal.clone() else {
            return false;
        };
        journal.changes.push(change.clone());
        if let Err(error) = self.persist_journal(&journal) {
            log_msg(
                &self.paths.log_file,
                &format!("adaptive journal write failed; action skipped: {error}"),
            );
            return false;
        }
        self.active_journal = Some(journal);

        match apply() {
            Ok(()) => true,
            Err(error) => {
                log_msg(
                    &self.paths.log_file,
                    &format!("adaptive actuator failed: {error}; restoring immediately"),
                );
                let restored = self.restore_change(&change).is_ok();
                if restored {
                    if let Some(mut journal) = self.active_journal.clone() {
                        if journal.changes.last() == Some(&change) {
                            journal.changes.pop();
                            // Only drop the in-memory entry once the
                            // cleaned journal is durably persisted; on
                            // persist failure keep it so session-end
                            // rollback (idempotent restore) can retry.
                            match self.persist_journal(&journal) {
                                Ok(()) => self.active_journal = Some(journal),
                                Err(error) => log_msg(
                                    &self.paths.log_file,
                                    &format!("adaptive journal cleanup failed: {error}"),
                                ),
                            }
                        }
                    }
                }
                false
            }
        }
    }

    /// Restores one adaptive journal change by action id. The journal entry is
    /// removed only after the restore succeeds, so a crash retries safely.
    pub(super) fn restore_adaptive_action(&mut self, action_id: &str) -> bool {
        let Some(journal) = self.active_journal.clone() else {
            return false;
        };
        let Some((index, change)) =
            journal
                .changes
                .iter()
                .enumerate()
                .find_map(|(index, change)| {
                    (change_action_id(change) == Some(action_id)).then(|| (index, change.clone()))
                })
        else {
            return true;
        };
        if let Err(error) = self.restore_change(&change) {
            log_msg(
                &self.paths.log_file,
                &format!("adaptive early restore failed ({action_id}): {error}"),
            );
            return false;
        }
        if let Some(mut journal) = self.active_journal.clone() {
            if index < journal.changes.len() {
                journal.changes.remove(index);
            }
            // BUG-004: report failure (and keep the in-memory entry) when
            // the cleaned journal cannot be persisted, so callers do not
            // claim a restore whose journal cleanup silently diverged.
            if let Err(error) = self.persist_journal(&journal) {
                log_msg(
                    &self.paths.log_file,
                    &format!("adaptive journal cleanup failed: {error}"),
                );
                return false;
            }
            self.active_journal = Some(journal);
        }
        true
    }
}

fn adaptive_policy_name(action_id: &str) -> String {
    format!("RadialGuard-adaptive-{action_id}")
}

pub(super) fn change_action_id(change: &JournalChange) -> Option<&str> {
    let action_id = match change {
        JournalChange::QosPolicy { action_id, .. }
        | JournalChange::ProcessSuspended { action_id, .. }
        | JournalChange::TuningRegistry { action_id, .. }
        | JournalChange::CoreParking { action_id, .. } => action_id,
        JournalChange::Service { .. } | JournalChange::Registry { .. } => return None,
    };
    (!action_id.is_empty()).then_some(action_id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptive::constants::CORE_PARKING_AC_VALUE;

    #[test]
    fn action_ids_are_only_read_from_adaptive_changes() {
        let catalog_qos = JournalChange::QosPolicy {
            name: "RG_Throttle_x".into(),
            action_id: String::new(),
        };
        assert_eq!(change_action_id(&catalog_qos), None);

        let adaptive_qos = JournalChange::QosPolicy {
            name: "RadialGuard-adaptive-1".into(),
            action_id: "adaptive-1".into(),
        };
        assert_eq!(change_action_id(&adaptive_qos), Some("adaptive-1"));
        assert_eq!(
            adaptive_policy_name("adaptive-1"),
            "RadialGuard-adaptive-adaptive-1"
        );
    }

    #[test]
    fn tuning_command_values_stay_inside_the_allowlist() {
        let key = format!("{TCP_ACK_KEY_PREFIX}{{iface}}");
        assert!(tuning::tcp_ack_allowlisted(&key, TCP_ACK_VALUE));
        assert_eq!(CORE_PARKING_AC_VALUE, 100);
    }
}
