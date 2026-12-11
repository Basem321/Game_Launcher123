use super::*;

impl GuardEngine {
    pub(super) fn on_game_stopped(&mut self) -> Response {
        self.manual_off_requested
            .store(false, std::sync::atomic::Ordering::Release);
        if self.active_journal.is_none() {
            self.recover_open_journal();
            if let Some(telemetry) = &self.telemetry {
                telemetry.set_session_active(false);
            }
            // BUG-005: never ack success while a journal still needs
            // rollback (failed retry above, or corrupt primary/backup).
            if self.paths.journal_file.exists() {
                return Response::Error {
                    code: "ROLLBACK_PENDING".into(),
                    msg: "Guard inactive but rollback is still pending; journal retained".into(),
                };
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
            return Response::Ack {
                message: "Guard already inactive".into(),
            };
        }
        let errs = self.rollback_active();
        *self
            .active_game_exe
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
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
