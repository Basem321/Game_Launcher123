use super::*;

impl GuardEngine {
    pub(super) fn on_game_started(&mut self, exe_hint: String, profile: String) -> Response {
        if let Some(j) = &self.active_journal {
            if j.game.exe.eq_ignore_ascii_case(&exe_hint) {
                return Response::Ack {
                    message: format!("already active for {}", j.game.exe),
                };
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

        let procs = process::snapshot_processes().unwrap_or_default();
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
                pid: None,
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
            match action {
                PlannedAction::DisableService { name } => {
                    match services::inspect_service(&name) {
                        Ok(snap) => {
                            let pre = JournalChange::Service {
                                name: name.clone(),
                                original_start: snap.original_start,
                                was_running: snap.was_running,
                            };
                            if self.push_and_sync(&mut journal, pre).is_ok() {
                                if let Err(e) = services::disable_and_stop(&name, &snap) {
                                    journal.changes.pop();
                                    let _ = self.persist_journal(&journal);
                                    notes.push(format!("service {name} skipped: {e}"));
                                }
                            }
                        }
                        Err(e) => notes.push(format!("service {name} inspect failed: {e}")),
                    }
                }
                PlannedAction::SetRegistryDword { key, value, desired } => {
                    match registry::read_hklm_dword(&key, &value) {
                        Ok(orig) => {
                            let pre = JournalChange::Registry {
                                key: key.clone(),
                                value: value.clone(),
                                original: orig,
                            };
                            if self.push_and_sync(&mut journal, pre).is_ok() {
                                if let Err(e) = registry::set_or_restore_hklm_dword(&key, &value, Some(desired)) {
                                    journal.changes.pop();
                                    let _ = self.persist_journal(&journal);
                                    notes.push(format!("registry {value} failed: {e}"));
                                }
                            }
                        }
                        Err(e) => notes.push(format!("registry {value} read failed: {e}")),
                    }
                }
                PlannedAction::SuspendApp { exe: target } => {
                    for (cand_pid, start_time) in
                        process::find_suspend_candidates(&target, &procs, &runtime_ctx.protected)
                    {
                        let pre = JournalChange::ProcessSuspended {
                            pid: cand_pid,
                            exe: target.clone(),
                            start_time,
                        };
                        if self.push_and_sync(&mut journal, pre).is_ok() {
                            if let Err(e) = process::suspend_pid(cand_pid, &target, start_time) {
                                journal.changes.pop();
                                let _ = self.persist_journal(&journal);
                                notes.push(format!("suspend {target}({cand_pid}) failed: {e}"));
                            }
                        }
                    }
                }
                PlannedAction::ThrottleApp { exe: target, policy_name, kbps } => {
                    let pre = JournalChange::QosPolicy {
                        name: policy_name.clone(),
                    };
                    if self.push_and_sync(&mut journal, pre).is_ok() {
                        if let Err(e) = qos::apply_throttle(&policy_name, &target, kbps) {
                            journal.changes.pop();
                            let _ = self.persist_journal(&journal);
                            notes.push(format!("qos {target} failed: {e}"));
                        }
                    }
                }
            }
        }

        let applied = journal.changes.len();
        *self.active_game_exe.lock().unwrap() = Some(journal.game.exe.clone());
        self.active_journal = Some(journal);
        self.agent_last_seen = Some(Instant::now());
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(true);
        }
        log_msg(
            &self.paths.log_file,
            &format!("GUARD ON: profile={profile} exe_hint={exe_hint} changes={applied} notes={}", notes.len()),
        );
        Response::Ack {
            message: format!("Guard active ({applied} changes, {} notes)", notes.len()),
        }
    }

    pub(super) fn on_game_stopped(&mut self) -> Response {
        if self.active_journal.is_none() {
            self.recover_open_journal();
            if let Some(telemetry) = &self.telemetry {
                telemetry.set_session_active(false);
            }
            return Response::Ack {
                message: "Guard already inactive".into(),
            };
        }
        if !rollback_triggers::should_rollback(
            rollback_triggers::RollbackTrigger::ManualOff,
            0,
            true,
            false,
            false,
        ) {
            return Response::Ack { message: "Guard already inactive".into() };
        }
        let errs = self.rollback_active();
        *self.active_game_exe.lock().unwrap() = None;
        if errs.is_empty() {
            Response::Ack {
                message: "Guard stopped and all changes rolled back".into(),
            }
        } else {
            Response::Error {
                code: "PARTIAL_ROLLBACK".into(),
                msg: errs.join("; "),
            }
        }
    }


}

