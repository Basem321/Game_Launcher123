use super::apply_guard::{apply_with_immediate_rollback, ApplyFailure};
use super::*;

impl GuardEngine {
    pub(super) fn on_game_started(&mut self, exe_hint: String, profile: String) -> Response {
        let procs = process::snapshot_processes().unwrap_or_default();
        let game_pid = process::find_game_pid(&exe_hint, &procs);
        if let Some(j) = &mut self.active_journal {
            if j.game.exe.eq_ignore_ascii_case(&exe_hint) {
                let message = format!("already active for {}", j.game.exe);
                // The launcher may report the game before ToolHelp can see it;
                // adopt the PID on the detector's later confirmation.
                let updated = (j.game.pid.is_none() && game_pid.is_some()).then(|| {
                    j.game.pid = game_pid;
                    j.clone()
                });
                if let Some(updated) = updated {
                    if let Err(e) = self.persist_journal(&updated) {
                        return Response::Error {
                            code: "JOURNAL_WRITE_FAILED".into(),
                            msg: format!("failed to persist game PID: {e}"),
                        };
                    }
                }
                return Response::Ack { message };
            }
            return Response::Error {
                code: "ALREADY_ACTIVE".into(),
                msg: format!("Guard active for {}", j.game.exe),
            };
        }

        if self.paths.journal_file.exists() {
            self.recover_open_journal();
            if self.active_journal.is_some() || self.paths.journal_file.exists() {
                return Response::Error {
                    code: "ROLLBACK_PENDING".into(),
                    msg: "previous Guard changes are still awaiting rollback".into(),
                };
            }
        }

        if self.profiles_unreadable {
            return Response::Error {
                code: "PROFILES_UNREADABLE".into(),
                msg: "profiles.json is unreadable and no valid backup is available; Guard activation refused"
                    .into(),
            };
        }

        let runtime_ctx = self.build_runtime_ctx(Some((None, &exe_hint)), &procs);
        let plan = match PolicyEngine::plan(&self.catalog, &self.profiles, &profile, &runtime_ctx) {
            Ok(p) => p,
            Err(e) => {
                return Response::Error {
                    code: "INVALID_PROFILE".into(),
                    msg: e.to_string(),
                };
            }
        };

        self.session_counter += 1;
        let mut journal = Journal::new(
            new_session_id(self.session_counter),
            utc_now_iso(),
            profile.clone(),
            GameRef {
                pid: game_pid,
                exe: exe_hint.clone(),
            },
        );
        if let Err(e) = self.persist_journal(&journal) {
            return Response::Error {
                code: "JOURNAL_WRITE_FAILED".into(),
                msg: format!("failed to write journal before actuation: {e}"),
            };
        }

        let mut notes = plan.warnings;
        for action in plan.actions {
            // BUG-006: also honor a manual Off that arrived while this
            // GameStarted waited for the engine lock — check BEFORE the
            // first actuator, not only between actions.
            if self
                .manual_off_requested
                .swap(false, std::sync::atomic::Ordering::AcqRel)
            {
                self.active_journal = Some(journal);
                let errors = self.rollback_active();
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                return if errors.is_empty() {
                    Response::Ack {
                        message: "Guard activation cancelled by Off; changes rolled back".into(),
                    }
                } else {
                    Response::Error {
                        code: "PARTIAL_ROLLBACK".into(),
                        msg: errors.join("; "),
                    }
                };
            }
            match action {
                PlannedAction::DisableService { name } => match services::inspect_service(&name) {
                    Ok(snap) => {
                        let pre = JournalChange::Service {
                            name: name.clone(),
                            original_start: snap.original_start,
                            was_running: snap.was_running,
                        };
                        if let Err(e) = self.push_and_sync(&mut journal, pre.clone()) {
                            notes
                                .push(format!("service {name} skipped: journal write failed: {e}"));
                        } else if let Err(failure) = apply_with_immediate_rollback(
                            || services::disable_and_stop(&name, &snap).map(|_| ()),
                            || self.restore_change(&pre),
                        ) {
                            match failure {
                                    ApplyFailure::Restored(e) => {
                                        journal.changes.pop();
                                        if let Err(e) = self.persist_journal(&journal) {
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
                        if let Err(e) = self.push_and_sync(&mut journal, pre.clone()) {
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
                                        if let Err(e) = self.persist_journal(&journal) {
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
                        process::find_suspend_candidates(&target, &procs, &runtime_ctx.protected)
                    {
                        let pre = JournalChange::ProcessSuspended {
                            pid: cand_pid,
                            exe: target.clone(),
                            start_time,
                            action_id: String::new(),
                        };
                        if let Err(e) = self.push_and_sync(&mut journal, pre.clone()) {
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
                                    if let Err(e) = self.persist_journal(&journal) {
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
                    if let Err(e) = self.push_and_sync(&mut journal, pre.clone()) {
                        notes.push(format!("qos {target} skipped: journal write failed: {e}"));
                    } else if let Err(failure) = apply_with_immediate_rollback(
                        || qos::apply_throttle(&policy_name, &target, kbps),
                        || self.restore_change(&pre),
                    ) {
                        match failure {
                            ApplyFailure::Restored(e) => {
                                journal.changes.pop();
                                if let Err(e) = self.persist_journal(&journal) {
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
                self.active_journal = Some(journal);
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(exe_hint.clone());
                let errors = self.rollback_active();
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                return if errors.is_empty() {
                    Response::Ack {
                        message: "Guard activation cancelled by Off; changes rolled back".into(),
                    }
                } else {
                    Response::Error {
                        code: "PARTIAL_ROLLBACK".into(),
                        msg: errors.join("; "),
                    }
                };
            }
        }

        let applied = journal.changes.len();
        *self
            .active_game_exe
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(journal.game.exe.clone());
        self.active_journal = Some(journal);
        self.agent_last_seen = Some(Instant::now());
        self.session_started = Some(Instant::now());
        self.adaptive_session_started_unix_ms = crate::paths::unix_now_ms();
        self.start_adaptive_session();
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(true);
        }
        log_msg(
            &self.paths.log_file,
            &format!(
                "GUARD ON: profile={profile} exe_hint={exe_hint} changes={applied} notes={}",
                notes.len()
            ),
        );
        Response::Ack {
            message: format!("Guard active ({applied} changes, {} notes)", notes.len()),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod apply_failure_tests;
