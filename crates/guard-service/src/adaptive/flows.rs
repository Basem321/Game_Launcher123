//! Flow separation: game UDP is never a candidate. Launcher TCP may be
//! throttled on TCP only (never suspended); all other flows are ordinary.

use radial_core::guard::ProtectedList;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowClass {
    Game,
    LauncherTcp,
    Other,
}

/// Classifies one process against the active game and its launcher.
pub fn classify(sample_exe: &str, game_exe: Option<&str>, launcher_exe: Option<&str>) -> FlowClass {
    let stem = ProtectedList::normalize_name(sample_exe);
    if stem.is_empty() {
        return FlowClass::Other;
    }
    if game_exe.is_some_and(|game| ProtectedList::normalize_name(game) == stem) {
        return FlowClass::Game;
    }
    if launcher_exe.is_some_and(|launcher| ProtectedList::normalize_name(launcher) == stem) {
        return FlowClass::LauncherTcp;
    }
    FlowClass::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_is_separated_and_launcher_is_tcp_only() {
        assert_eq!(
            classify("game.exe", Some("Game.exe"), Some("RadialLauncher.exe")),
            FlowClass::Game
        );
        assert_eq!(
            classify(
                "RadialLauncher.exe",
                Some("game.exe"),
                Some("RadialLauncher.exe")
            ),
            FlowClass::LauncherTcp
        );
        assert_eq!(
            classify("sync.exe", Some("game.exe"), Some("RadialLauncher.exe")),
            FlowClass::Other
        );
    }
}
