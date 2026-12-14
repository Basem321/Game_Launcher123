//! Pure game detection scoring (Section 6.1) and 8s/30s debounce state machine.

use std::time::Duration;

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

pub use crate::scorer_debounce::{DebounceAction, GameDebounce};
