#[cfg(test)]
use crate::scorer::{START_DEBOUNCE, STOP_DEBOUNCE};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebounceAction {
    None,
    Activate { pid: u32, exe: String },
    Deactivate { pid: u32 },
}

#[derive(Debug, Clone)]
enum Phase {
    Idle,
    PendingStart {
        pid: u32,
        exe: String,
        since: Instant,
    },
    Active {
        pid: u32,
        exe: String,
    },
    PendingStop {
        pid: u32,
        exe: String,
        since: Instant,
    },
    /// BUG-026: identity changed while active. The old game is stopped
    /// through the normal stop debounce, then the new candidate goes
    /// through a fresh start debounce â€” never a silent PID swap.
    PendingSwap {
        old_pid: u32,
        old_exe: String,
        new_pid: u32,
        new_exe: String,
        since: Instant,
    },
}

/// Enforces the profile's start/stop debounce (e.g. Alt+F4 and quick relaunch).
pub struct GameDebounce {
    phase: Phase,
    start_debounce: Duration,
    stop_debounce: Duration,
}

impl GameDebounce {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::with_delays(START_DEBOUNCE, STOP_DEBOUNCE)
    }

    /// Builds a debounce using `detect_delay_s` and `restore_delay_s` from a profile.
    pub fn with_delays(start_debounce: Duration, stop_debounce: Duration) -> Self {
        // BUG-032: profile-supplied delays are config, not trusted
        // magnitudes â€” cap them so `Instant + Duration` can never
        // overflow on absurd values from guard.json/profiles.json.
        const MAX_DELAY: Duration = Duration::from_secs(3600);
        Self {
            phase: Phase::Idle,
            start_debounce: start_debounce.min(MAX_DELAY),
            stop_debounce: stop_debounce.min(MAX_DELAY),
        }
    }

    /// Records an event-derived candidate without polling process state.
    pub fn observe(&mut self, candidate: Option<(u32, String)>, now: Instant) {
        match (self.phase.clone(), candidate) {
            (Phase::Idle, None) => {}
            (Phase::Idle, Some((pid, exe))) => {
                self.phase = Phase::PendingStart {
                    pid,
                    exe,
                    since: now,
                };
            }
            (Phase::PendingStart { .. }, None) => {
                self.phase = Phase::Idle;
            }
            (
                Phase::PendingStart {
                    pid: old_pid,
                    exe: old_exe,
                    ..
                },
                Some((pid, exe)),
            ) => {
                // BUG-026: identity is (pid, exe) â€” a reused PID with a
                // different exe (or vice versa) restarts the debounce
                // instead of inheriting the old candidate's confirmation.
                if old_pid != pid || old_exe != exe {
                    self.phase = Phase::PendingStart {
                        pid,
                        exe,
                        since: now,
                    };
                }
            }
            (Phase::Active { pid, exe }, None) => {
                self.phase = Phase::PendingStop {
                    pid,
                    exe,
                    since: now,
                };
            }
            (
                Phase::Active {
                    pid: active_pid,
                    exe: active_exe,
                },
                Some((pid, exe)),
            ) => {
                if active_exe != exe {
                    self.phase = Phase::PendingSwap {
                        old_pid: active_pid,
                        old_exe: active_exe,
                        new_pid: pid,
                        new_exe: exe,
                        since: now,
                    };
                } else if active_pid != pid {
                    // Same game relaunched with a new PID: track the new
                    // PID without toggling Guard off/on.
                    self.phase = Phase::Active { pid, exe };
                }
            }
            (Phase::PendingStop { .. }, None) => {}
            (
                Phase::PendingStop {
                    pid: stop_pid,
                    exe: stop_exe,
                    since,
                },
                Some((pid, exe)),
            ) => {
                if stop_exe == exe {
                    // Game came back within the stop debounce (possibly
                    // relaunched under a new PID) â€” keep Guard active
                    // without toggling off!
                    self.phase = Phase::Active { pid, exe };
                } else {
                    self.phase = Phase::PendingSwap {
                        old_pid: stop_pid,
                        old_exe: stop_exe,
                        new_pid: pid,
                        new_exe: exe,
                        since,
                    };
                }
            }
            (Phase::PendingSwap { .. }, None) => {
                // New candidate vanished mid-swap: fall back to a plain
                // pending stop of the still-active old identity.
                if let Phase::PendingSwap {
                    old_pid,
                    old_exe,
                    since,
                    ..
                } = self.phase.clone()
                {
                    self.phase = Phase::PendingStop {
                        pid: old_pid,
                        exe: old_exe,
                        since,
                    };
                }
            }
            (
                Phase::PendingSwap {
                    old_pid,
                    old_exe,
                    new_pid,
                    new_exe,
                    since,
                },
                Some((pid, exe)),
            ) => {
                if new_pid != pid || new_exe != exe {
                    self.phase = Phase::PendingSwap {
                        old_pid,
                        old_exe,
                        new_pid: pid,
                        new_exe: exe,
                        since,
                    };
                }
            }
        }
    }

    /// Completes a pending transition at its one-shot deadline.
    pub fn advance(&mut self, now: Instant) -> DebounceAction {
        match &self.phase {
            Phase::PendingStart { pid, exe, since }
                if now.duration_since(*since) >= self.start_debounce =>
            {
                let action = DebounceAction::Activate {
                    pid: *pid,
                    exe: exe.clone(),
                };
                self.phase = Phase::Active {
                    pid: *pid,
                    exe: exe.clone(),
                };
                action
            }
            Phase::PendingStop { pid, since, .. }
                if now.duration_since(*since) >= self.stop_debounce =>
            {
                let action = DebounceAction::Deactivate { pid: *pid };
                self.phase = Phase::Idle;
                action
            }
            Phase::PendingSwap {
                old_pid,
                new_pid,
                new_exe,
                since,
                ..
            } if now.duration_since(*since) >= self.stop_debounce => {
                // Stop debounce elapsed for the old identity: deactivate
                // it, then require a fresh start debounce for the new one.
                let action = DebounceAction::Deactivate { pid: *old_pid };
                self.phase = Phase::PendingStart {
                    pid: *new_pid,
                    exe: new_exe.clone(),
                    since: now,
                };
                action
            }
            _ => DebounceAction::None,
        }
    }

    /// Returns the next pending deadline so the event loop can block instead of polling.
    pub fn next_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::PendingStart { since, .. } => Some(since + self.start_debounce),
            Phase::PendingStop { since, .. } | Phase::PendingSwap { since, .. } => {
                Some(since + self.stop_debounce)
            }
            Phase::Idle | Phase::Active { .. } => None,
        }
    }

    /// Compatibility helper for callers that receive a new candidate with each event.
    #[cfg(test)]
    pub fn step(&mut self, candidate: Option<(u32, String)>, now: Instant) -> DebounceAction {
        self.observe(candidate, now);
        self.advance(now)
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        matches!(
            self.phase,
            Phase::Active { .. } | Phase::PendingStop { .. } | Phase::PendingSwap { .. }
        )
    }

    pub fn force_reset(&mut self) {
        self.phase = Phase::Idle;
    }
}

#[cfg(test)]
#[path = "scorer_tests.rs"]
mod tests;
