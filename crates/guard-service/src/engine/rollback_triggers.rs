//! Pure rollback trigger decisions; the clock is supplied by the caller.

const AGENT_TIMEOUT_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy)]
pub(super) enum RollbackTrigger {
    StartupRecovery,
    AgentDisconnected,
    ManualOff,
    ServiceStop,
}

pub(super) fn should_rollback(
    trigger: RollbackTrigger,
    elapsed_ms: u64,
    session_active: bool,
    journal_open: bool,
    game_running: bool,
) -> bool {
    match trigger {
        RollbackTrigger::StartupRecovery => journal_open,
        RollbackTrigger::AgentDisconnected => {
            session_active && agent_timeout_elapsed(elapsed_ms) && !game_running
        }
        RollbackTrigger::ManualOff | RollbackTrigger::ServiceStop => session_active,
    }
}

pub(super) fn agent_timeout_elapsed(elapsed_ms: u64) -> bool {
    elapsed_ms >= AGENT_TIMEOUT_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_recovers_only_an_open_journal() {
        assert!(should_rollback(RollbackTrigger::StartupRecovery, 0, false, true, false));
        assert!(!should_rollback(RollbackTrigger::StartupRecovery, 0, false, false, false));
    }

    #[test]
    fn disconnected_agent_waits_thirty_seconds_and_requires_no_game() {
        let due = RollbackTrigger::AgentDisconnected;
        assert!(!should_rollback(due, 29_999, true, false, false));
        assert!(!should_rollback(due, 30_000, true, false, true));
        assert!(should_rollback(due, 30_000, true, false, false));
    }

    #[test]
    fn manual_off_rolls_back_an_active_session_immediately() {
        assert!(should_rollback(RollbackTrigger::ManualOff, 0, true, false, true));
        assert!(!should_rollback(RollbackTrigger::ManualOff, 0, false, false, false));
    }

    #[test]
    fn service_stop_rolls_back_an_active_session() {
        assert!(should_rollback(RollbackTrigger::ServiceStop, 0, true, false, true));
        assert!(!should_rollback(RollbackTrigger::ServiceStop, 0, false, false, false));
    }

}
