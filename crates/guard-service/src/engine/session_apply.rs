use super::apply_guard::{apply_with_immediate_rollback, ApplyFailure};
use super::*;
use radial_core::guard::PlanResult;

impl GuardEngine {
    pub(super) fn apply_plan_actions(
        &mut self,
        journal: &mut Journal,
        plan: PlanResult,
        exe_hint: &str,
        procs: &[process::ProcEntry],
        runtime_ctx: &RuntimeContext,
    ) -> Result<Vec<String>, Response> {
        let mut notes = plan.warnings;
        for action in plan.actions {
            // BUG-006: also honor a manual Off that arrived while this
            // GameStarted waited for the engine lock â€” check BEFORE the
            // first actuator, not only between actions.
            if self
                .manual_off_requested
                .swap(false, std::sync::atomic::Ordering::AcqRel)
            {
                self.active_journal = Some(journal.clone());
                let errors = self.rollback_active();
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                return Err(if errors.is_empty() {
                    Response::Ack {
                        message: "Guard activation cancelled by Off; changes rolled back".into(),
                    }
                } else {
                    Response::Error {
                        code: "PARTIAL_ROLLBACK".into(),
                        msg: errors.join("; "),
                    }
                });
            }
            match action {
                PlannedAction::DisableService { name } => match services::inspect_service(&name) {
                    Ok(snap) => {
                        let pre = JournalChange::Service {
                            name: name.clone(),
                            original_start: snap.original_start,
                            was_running: snap.was_running,
                        };
                        if let Err(e) = self.push_and_sync(journal, pre.clone()) {
                            notes
                                .push(format!("service {name} skipped: journal write failed: {e}"));
                        } else if let Err(failure) = apply_with_immediate_rollback(
                            || services::disable_and_stop(&name, &snap).map(|_| ()),
                            || self.restore_change(&pre),
                        ) {
                            match failure {
                                    ApplyFailure::Restored(e) => {
                                        journal.changes.pop();
                                        if let Err(e) = self.persist_journal(journal) {
                                            notes.push(format!(
                                                "journal cleanup persist failed: {e}"
                                            ));
                                        }
                                        notes.push(format!("service {name} skipped: {e}"));
                                    }
                                    ApplyFailure::RestorePending { apply, restore } => notes.push(format!(
                                        "service {name} failed: {apply}; restore retry pending: {restore}"
                                    )),
                                }
                        }
                    }
                    Err(e) => notes.push(format!("service {name} inspect failed: {e}")),
                },
                PlannedAction::SetRegistryDword {
                    key,
                    value,
                    desired,
                } => match registry::read_hklm_dword_with_key_state(&key, &value) {
                    Ok((orig, key_exists)) => {
                        let pre = JournalChange::Registry {
                            key: key.clone(),
                            value: value.clone(),
                            original: orig,
                            key_created: !key_exists,
                        };
                        if let Err(e) = self.push_and_sync(journal, pre.clone()) {
                            notes.push(format!(
                                "registry {value} skipped: journal write failed: {e}"
                            ));
                        } else if let Err(failure) = apply_with_immediate_rollback(
                            || {
                                registry::set_or_restore_hklm_dword(
                                    &key,
                                    &value,
                                    Some(desired),
                                    false,
                                )
                            },
                            || self.restore_change(&pre),
                        ) {
                            match failure {
                                    ApplyFailure::Restored(e) => {
                                        journal.changes.pop();
                                        if let Err(e) = self.persist_journal(journal) {
                                            notes.push(format!(
                                                "journal cleanup persist failed: {e}"
                                            ));
                                        }
                                        notes.push(format!("registry {value} failed: {e}"));
                                    }
                                    ApplyFailure::RestorePending { apply, restore } => notes.push(format!(
                                        "registry {value} failed: {apply}; restore retry pending: {restore}"
                                    )),
                                }
                        }
                    }
                    Err(e) => notes.push(format!("registry {value} read failed: {e}")),
                },
                PlannedAction::SuspendApp { exe: target } => {
                    for (cand_pid, start_time) in
                        process::find_suspend_candidates(&target, procs, &runtime_ctx.protected)
                    {
                        let pre = JournalChange::ProcessSuspended {
                            pid: cand_pid,
                            exe: target.clone(),
                            start_time,
                            action_id: String::new(),
                        };
                        if let Err(e) = self.push_and_sync(journal, pre.clone()) {
                            notes.push(format!(
                                "suspend {target}({cand_pid}) skipped: journal write failed: {e}"
                            ));
                        } else if let Err(failure) = apply_with_immediate_rollback(
                            || process::suspend_pid(cand_pid, &target, start_time).map(|_| ()),
                            || self.restore_change(&pre),
                        ) {
                            match failure {
                                ApplyFailure::Restored(e) => {
                                    journal.changes.pop();
                                    if let Err(e) = self.persist_journal(journal) {
                                        notes.push(format!(
                                            "journal cleanup persist failed: {e}"
                                        ));
                                    }
                                    notes.push(format!(
                                        "suspend {target}({cand_pid}) failed: {e}"
                                    ));
                                }
                                ApplyFailure::RestorePending { apply, restore } => notes.push(format!(
                                    "suspend {target}({cand_pid}) failed: {apply}; restore retry pending: {restore}"
                                )),
                            }
                        }
                    }
                }
                PlannedAction::ThrottleApp {
                    exe: target,
                    policy_name,
                    kbps,
                } => {
                    let pre = JournalChange::QosPolicy {
                        name: policy_name.clone(),
                        action_id: String::new(),
                    };
                    if let Err(e) = self.push_and_sync(journal, pre.clone()) {
                        notes.push(format!("qos {target} skipped: journal write failed: {e}"));
                    } else if let Err(failure) = apply_with_immediate_rollback(
                        || qos::apply_throttle(&policy_name, &target, kbps),
                        || self.restore_change(&pre),
                    ) {
                        match failure {
                            ApplyFailure::Restored(e) => {
                                journal.changes.pop();
                                if let Err(e) = self.persist_journal(journal) {
                                    notes.push(format!("journal cleanup persist failed: {e}"));
                                }
                                notes.push(format!("qos {target} failed: {e}"));
                            }
                            ApplyFailure::RestorePending { apply, restore } => notes.push(format!(
                                "qos {target} failed: {apply}; restore retry pending: {restore}"
                            )),
                        }
                    }
                }
            }

            // A manual Off may arrive while an actuator is running. Finish
            // the current mutation, then stop applying new actions and roll
            // back the already journaled work before releasing the engine.
            if self
                .manual_off_requested
                .swap(false, std::sync::atomic::Ordering::AcqRel)
            {
                self.active_journal = Some(journal.clone());
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(exe_hint.to_owned());
                let errors = self.rollback_active();
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                return Err(if errors.is_empty() {
                    Response::Ack {
                        message: "Guard activation cancelled by Off; changes rolled back".into(),
                    }
                } else {
                    Response::Error {
                        code: "PARTIAL_ROLLBACK".into(),
                        msg: errors.join("; "),
                    }
                });
            }
        }
        Ok(notes)
    }
}
