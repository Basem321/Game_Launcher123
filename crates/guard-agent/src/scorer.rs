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
    /// Process has `d3d11.dll`, `d3d12.dll`, or `vulkan-1.dll` loaded (+1).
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
        self.score() >= ACTIVATION_THRESHOLD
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

/// Enforces 8s start debounce and 30s stop debounce (e.g. Alt+F4 and quick relaunch).
pub struct GameDebounce {
    phase: Phase,
}

impl GameDebounce {
    pub fn new() -> Self {
        Self { phase: Phase::Idle }
    }

    /// Advances state given the currently detected game candidate (if any) at `now`.
    pub fn step(&mut self, candidate: Option<(u32, String)>, now: Instant) -> DebounceAction {
        match (&self.phase, candidate) {
            (Phase::Idle, None) => DebounceAction::None,
            (Phase::Idle, Some((pid, exe))) => {
                self.phase = Phase::PendingStart {
                    pid,
                    exe,
                    since: now,
                };
                DebounceAction::None
            }
            (Phase::PendingStart { since, .. }, None) => {
                let _ = since;
                self.phase = Phase::Idle;
                DebounceAction::None
            }
            (Phase::PendingStart { pid: old_pid, exe: old_exe, since }, Some((pid, exe))) => {
                if *old_pid != pid {
                    self.phase = Phase::PendingStart {
                        pid,
                        exe,
                        since: now,
                    };
                    DebounceAction::None
                } else if now.duration_since(*since) >= START_DEBOUNCE {
                    let act_exe = old_exe.clone();
                    self.phase = Phase::Active { pid };
                    DebounceAction::Activate { pid, exe: act_exe }
                } else {
                    DebounceAction::None
                }
            }
            (Phase::Active { pid, .. }, None) => {
                self.phase = Phase::PendingStop {
                    pid: *pid,
                    since: now,
                };
                DebounceAction::None
            }
            (Phase::Active { pid: active_pid }, Some((pid, _))) => {
                if *active_pid != pid {
                    self.phase = Phase::Active { pid };
                }
                DebounceAction::None
            }
            (Phase::PendingStop { pid, since, .. }, None) => {
                let stop_pid = *pid;
                if now.duration_since(*since) >= STOP_DEBOUNCE {
                    self.phase = Phase::Idle;
                    DebounceAction::Deactivate { pid: stop_pid }
                } else {
                    DebounceAction::None
                }
            }
            (Phase::PendingStop { .. }, Some((pid, _))) => {
                // Game came back within 30s — keep Guard active without toggling off!
                self.phase = Phase::Active { pid };
                DebounceAction::None
            }
        }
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
mod tests {
    use super::*;

    #[test]
    fn browser_video_fullscreen_plus_d3d_does_not_trigger() {
        let sig = DetectionSignals {
            fullscreen_d3d: true, // +2
            graphics_dll_loaded: true, // +1
            ..Default::default()
        };
        assert_eq!(sig.score(), 3);
        assert!(!sig.is_game());
    }

    #[test]
    fn discovered_game_with_d3d_or_fullscreen_triggers() {
        let sig = DetectionSignals {
            in_discovered_library: true, // +3
            graphics_dll_loaded: true, // +1
            ..Default::default()
        };
        assert_eq!(sig.score(), 4);
        assert!(sig.is_game());

        let sig_ac = DetectionSignals {
            in_discovered_library: true, // +3
            anti_cheat_active: true, // +3
            ..Default::default()
        };
        assert!(sig_ac.score() >= 4);
        assert!(sig_ac.is_game());
    }

    #[test]
    fn debounce_requires_8s_start_and_30s_stop() {
        let mut db = GameDebounce::new();
        let t0 = Instant::now();

        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0 + Duration::from_secs(7)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((100, "game.exe".into())), t0 + Duration::from_secs(8)),
            DebounceAction::Activate {
                pid: 100,
                exe: "game.exe".into()
            }
        );

        // Disappears for 20s, then returns -> stays active without Deactivate
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(10)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(Some((101, "game.exe".into())), t0 + Duration::from_secs(25)),
            DebounceAction::None
        );
        assert!(db.is_active());

        // Disappears for 30s -> Deactivate
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(30)),
            DebounceAction::None
        );
        assert_eq!(
            db.step(None, t0 + Duration::from_secs(60)),
            DebounceAction::Deactivate { pid: 101 }
        );
        assert!(!db.is_active());
    }
}
