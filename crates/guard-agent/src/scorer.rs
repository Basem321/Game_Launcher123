//! Pure game detection scoring (Section 6.1) and 8s/30s debounce state machine.

use std::time::{Duration, Instant};

pub const ACTIVATION_THRESHOLD: u32 = 4;
pub const START_DEBOUNCE: Duration = Duration::from_secs(8);
pub const STOP_DEBOUNCE: Duration = Duration::from_secs(30);

/// Signals collected for a candidate foreground/running process.
#[derive(Debug, Clone, Copy, Default)]
pub struct DetectionSignals {
    /// Exe or install folder matches `library.json` (+3).
    pub in_discovered_library: bool,
    /// Known anti-cheat process is currently active (+3).
    pub anti_cheat_active: bool,
    /// Foreground window belongs to this PID and `SHQueryUserNotificationState == D3D_FULL_SCREEN` (+2).
    pub fullscreen_d3d: bool,
    /// Process has `d3d11.dll`, `d3d12.dll`, or `vulkan-1.dll` loaded (+1; disabled by default).
    pub graphics_dll_loaded: bool,
    /// User manually added this exe (+5).
    pub user_manual_exe: bool,
}

impl DetectionSignals {
    pub fn score(self) -> u32 {
        let mut total = 0;
        if self.in_discovered_library {
            total += 3;
        }
        if self.anti_cheat_active {
            total += 3;
        }
        if self.fullscreen_d3d {
            total += 2;
        }
        if self.graphics_dll_loaded {
            total += 1;
        }
        if self.user_manual_exe {
            total += 5;
        }
        total
    }

    #[cfg(test)]
    pub fn is_game(self) -> bool {
        self.is_game_with_threshold(ACTIVATION_THRESHOLD)
    }

    #[cfg(test)]
    pub fn is_game_with_threshold(self, threshold: u32) -> bool {
        self.score() >= threshold
    }
}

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
    },
    PendingStop {
        pid: u32,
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
        Self {
            phase: Phase::Idle,
            start_debounce,
            stop_debounce,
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
            (Phase::PendingStart { pid: old_pid, .. }, Some((pid, exe))) => {
                if old_pid != pid {
                    self.phase = Phase::PendingStart {
                        pid,
                        exe,
                        since: now,
                    };
                }
            }
            (Phase::Active { pid, .. }, None) => {
                self.phase = Phase::PendingStop {
                    pid,
                    since: now,
                };
            }
            (Phase::Active { pid: active_pid }, Some((pid, _))) => {
                if active_pid != pid {
                    self.phase = Phase::Active { pid };
                }
            }
            (Phase::PendingStop { .. }, None) => {}
            (Phase::PendingStop { .. }, Some((pid, _))) => {
                // Game came back within 30s â€” keep Guard active without toggling off!
                self.phase = Phase::Active { pid };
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
                self.phase = Phase::Active { pid: *pid };
                action
            }
            Phase::PendingStop { pid, since }
                if now.duration_since(*since) >= self.stop_debounce =>
            {
                let action = DebounceAction::Deactivate { pid: *pid };
                self.phase = Phase::Idle;
                action
            }
            _ => DebounceAction::None,
        }
    }

    /// Returns the next pending deadline so the event loop can block instead of polling.
    pub fn next_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::PendingStart { since, .. } => Some(since + self.start_debounce),
            Phase::PendingStop { since, .. } => Some(since + self.stop_debounce),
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
        matches!(self.phase, Phase::Active { .. } | Phase::PendingStop { .. })
    }

    pub fn force_reset(&mut self) {
        self.phase = Phase::Idle;
    }
}

#[cfg(test)]
#[path = "scorer_tests.rs"]
mod tests;
