//! Engine integration for the adaptive controller: session-scoped state,
//! journal-before-mutation actuation, early restore, and memory persistence.

use super::*;
use crate::adaptive::constants::LAUNCHER_EXE;
use crate::adaptive::memory::AdaptiveMemory;
use crate::adaptive::tuning;
use crate::adaptive::{AdaptiveCommand, AdaptiveController};
use std::collections::VecDeque;

impl GuardEngine {
    /// Loads memory, tuning gate, and a trusted baseline once per session.
    pub(super) fn start_adaptive_session(&mut self) {
        let now_s = crate::paths::unix_now();
        let mut warnings = Vec::new();
        let (memory, warning) = AdaptiveMemory::load(&self.paths.adaptive_memory_file);
        warnings.extend(warning);
        let (gate, warning) = tuning::load(&self.paths.tuning_gate_file);
        warnings.extend(warning);
        let (baseline, warning) =
            crate::adaptive::baseline::load(&self.paths.adaptive_baseline_file);
        warnings.extend(warning);
        let baseline = baseline.filter(|value| value.is_usable(now_s));
        if baseline.is_none() {
            warnings.push(String::from(
                "adaptive Guard has no trusted baseline; this session measures only",
            ));
        }
        for warning in &warnings {
            log_msg(&self.paths.log_file, warning);
        }
        self.adaptive_warnings = warnings;
        self.adaptive = Some(AdaptiveController::new(memory, gate, baseline));
    }

    /// Saves memory and, only after a quiet session, a new baseline.
    pub(super) fn finish_adaptive_session(&mut self) {
        let Some(mut controller) = self.adaptive.take() else {
            return;
        };
        let now_s = crate::paths::unix_now();
        let now_ms = self.adaptive_now_ms();
        if let Some(baseline) = controller.finish_session(now_ms, now_s) {
            if let Err(error) =
                crate::adaptive::baseline::save(&self.paths.adaptive_baseline_file, &baseline)
            {
                log_msg(
                    &self.paths.log_file,
                    &format!("adaptive baseline save failed: {error}"),
                );
            }
        }
        if let Err(error) = controller.save_memory(&self.paths.adaptive_memory_file) {
            log_msg(
                &self.paths.log_file,
                &format!("adaptive memory save failed: {error}"),
            );
        }
    }

    fn adaptive_now_ms(&self) -> u64 {
        self.session_started
            .map(|started| started.elapsed().as_millis().min(u64::MAX as u128) as u64)
            .unwrap_or(0)
    }

    /// Watchdog tick: measure, decide, and apply at most a few commands.
    pub fn adaptive_tick(&mut self) {
        if self.adaptive.is_none() || self.active_journal.is_none() {
            return;
        }
        let Some(telemetry) = &self.telemetry else {
            return;
        };
        let snapshot = telemetry.snapshot.lock().unwrap().clone();
        let mut signals = snapshot.adaptive;
        let Some(journal) = &self.active_journal else {
            return;
        };
        let procs = process::snapshot_processes().unwrap_or_default();
        let game_tree_pids = journal
            .game
            .pid
            .map(|pid| process::collect_process_tree(pid, &procs))
            .unwrap_or_default();
        signals.protected = ProtectedContext {
            game_pid: journal.game.pid,
            game_exe: Some(journal.game.exe.clone()),
            game_tree_pids,
            protected_folders: Vec::new(),
            user_protected: self.profiles.user_protected.clone(),
        };
        signals.game_exe = Some(journal.game.exe.clone());
        signals.launcher_exe = Some(LAUNCHER_EXE.into());
        signals.session_started_unix_ms = self.adaptive_session_started_unix_ms;

        let now_ms = self.adaptive_now_ms();
        let now_s = crate::paths::unix_now();
        let now_utc = crate::paths::utc_now_iso();
        let Some(controller) = self.adaptive.as_mut() else {
            return;
        };
        let commands = controller.tick(&signals, now_ms, now_s, &now_utc);
        self.apply_adaptive_commands(commands, now_ms, now_s, &now_utc);
    }
    fn apply_adaptive_commands(
        &mut self,
        commands: Vec<AdaptiveCommand>,
        now_ms: u64,
        now_s: u64,
        now_utc: &str,
    ) {
        let mut queue: VecDeque<AdaptiveCommand> = commands.into();
        let mut budget = 16;
        while let Some(command) = queue.pop_front() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let (action_id, ok) = self.apply_adaptive_command(command);
            let Some(controller) = self.adaptive.as_mut() else {
                return;
            };
            queue.extend(controller.on_result(&action_id, ok, now_ms, now_s, now_utc));
        }
    }

    pub(super) fn protect_app(&mut self, exe: String) -> Response {
        let saved = self.add_user_protected(exe.clone());
        if matches!(saved, Response::Error { .. }) {
            return saved;
        }
        let ids: Vec<String> = self
            .adaptive
            .as_ref()
            .map(|controller| {
                controller
                    .report()
                    .actions
                    .into_iter()
                    .filter(|action| action.exe.eq_ignore_ascii_case(&exe))
                    .map(|action| action.id)
                    .collect()
            })
            .unwrap_or_default();
        let mut errors = Vec::new();
        for id in ids {
            if let Some(controller) = self.adaptive.as_mut() {
                controller.on_user_restore(
                    &id,
                    crate::paths::unix_now(),
                    &crate::paths::utc_now_iso(),
                );
            }
            if !self.restore_adaptive_action(&id) {
                errors.push(id);
            }
        }
        if errors.is_empty() {
            Response::Ack {
                message: format!("'{exe}' protected; adaptive actions restored"),
            }
        } else {
            Response::Error {
                code: "RESTORE_PENDING".into(),
                msg: format!(
                    "protected '{exe}' but restore is pending: {}",
                    errors.join(", ")
                ),
            }
        }
    }

    pub(super) fn restore_offender(&mut self, id: &str) -> Response {
        if id.is_empty() || id.len() > crate::adaptive::constants::MAX_OFFENDER_ID_BYTES {
            return Response::Error {
                code: "BAD_OFFENDER_ID".into(),
                msg: String::from("offender id is empty or too long"),
            };
        }
        let known = self
            .adaptive
            .as_ref()
            .is_some_and(|controller| controller.report().actions.iter().any(|a| a.id == id));
        if !known {
            return Response::Ack {
                message: format!("no active adaptive action '{id}'"),
            };
        }
        if let Some(controller) = self.adaptive.as_mut() {
            controller.on_user_restore(id, crate::paths::unix_now(), &crate::paths::utc_now_iso());
        }
        if self.restore_adaptive_action(id) {
            Response::Ack {
                message: format!("adaptive action '{id}' restored"),
            }
        } else {
            Response::Error {
                code: "RESTORE_PENDING".into(),
                msg: format!("adaptive action '{id}' could not be restored yet"),
            }
        }
    }
}
