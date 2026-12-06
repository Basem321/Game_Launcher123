//! Pure rollback trigger decisions; the clock is supplied by the caller.

const AGENT_TIMEOUT_MS: u64 = 30_000;
/// Hard cap so a lost agent can never leave Guard active forever, even when a
/// matching game process (or a recycled PID) would otherwise mask the failure.
const MAX_SESSION_MS: u64 = 12 * 60 * 60 * 1000;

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

pub(super) fn session_ttl_elapsed(elapsed_ms: u64) -> bool {
    elapsed_ms >= MAX_SESSION_MS
}

/// Matches by PID when the journal recorded one, otherwise by executable name.
pub(super) fn game_process_matches(
    game_pid: Option<u32>,
    game_exe: &str,
    process_pid: u32,
    process_exe: &str,
) -> bool {
    process_exe.eq_ignore_ascii_case(game_exe) && game_pid.is_none_or(|pid| pid == process_pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_recovers_only_an_open_journal() {
        assert!(should_rollback(
            RollbackTrigger::StartupRecovery,
            0,
            false,
            true,
            false
        ));
        assert!(!should_rollback(
            RollbackTrigger::StartupRecovery,
            0,
            false,
            false,
            false
        ));
    }

    #[test]
    fn disconnected_agent_waits_thirty_seconds_and_requires_no_game() {
        let due = RollbackTrigger::AgentDisconnected;
        assert!(!should_rollback(due, 29_999, true, false, false));
        assert!(!should_rollback(due, 30_000, true, false, true));
        assert!(should_rollback(due, 30_000, true, false, false));
    }

    #[test]
    fn watchdog_matches_recorded_pid_and_exe_without_a_process_handle() {
        assert!(game_process_matches(Some(42), "game.exe", 42, "GAME.EXE"));
        assert!(!game_process_matches(Some(42), "game.exe", 43, "game.exe"));
        assert!(!game_process_matches(Some(42), "game.exe", 42, "other.exe"));
        // Older journals without a PID still match by executable name.
        assert!(game_process_matches(None, "game.exe", 99, "game.exe"));
    }

    #[test]
    fn session_ttl_is_a_hard_twelve_hour_cap() {
        assert!(!session_ttl_elapsed(MAX_SESSION_MS - 1));
        assert!(session_ttl_elapsed(MAX_SESSION_MS));
    }

    #[test]
    fn manual_off_rolls_back_an_active_session_immediately() {
        assert!(should_rollback(
            RollbackTrigger::ManualOff,
            0,
            true,
            false,
            true
        ));
        assert!(!should_rollback(
            RollbackTrigger::ManualOff,
            0,
            false,
            false,
            false
        ));
    }

    #[test]
    fn service_stop_rolls_back_an_active_session() {
        assert!(should_rollback(
            RollbackTrigger::ServiceStop,
            0,
            true,
            false,
            true
        ));
        assert!(!should_rollback(
            RollbackTrigger::ServiceStop,
            0,
            false,
            false,
            false
        ));
    }
}
