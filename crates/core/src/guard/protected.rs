//! Hardcoded safety Deny List that always overrides catalogs and user configuration.

/// Executable stem prefixes (lowercased, without `.exe`) that must never be touched.
const PROTECTED_EXE_PREFIXES: &[&str] = &[
    // Anti-cheat drivers/services/helpers (Master Plan 6.3)
    "easyanticheat",
    "beservice",
    "bedaisy",
    "vgc",
    "vgk",
    "vgtray",
    "faceit",
    "eaanticheat",
    "gameguard",
    "npggsvc",
    "xigncode",
    "xxd-0",
    "javelin",
    "esea",
    "ricochet",
    "punkbuster",
    "pnkbstr",
    "equ8",
    "mhyprot",
    "hoYoProtect",
    "ace-base",
    "ace-game",
    "sguard",
    "wellbia",
    "nprotect",
    // Voice chat & communication
    "discord",
    "teamspeak",
    "ts3client",
    "mumble",
    "ventrilo",
    // VPNs and ping boosters
    "openvpn",
    "wireguard",
    "wg-quick",
    "cloudflare-warp",
    "warp-svc",
    "tailscale",
    "exitlag",
    "wtfast",
    "mudfish",
    "noping",
    "protonvpn",
    "mullvad",
    "nordvpn",
    "expressvpn",
    "hamachi",
    // Critical Windows system processes
    "csrss",
    "lsass",
    "wininit",
    "services",
    "smss",
    "winlogon",
    "dwm",
    "svchost",
    "system",
    "registry",
    "idle",
    "explorer",
    "fontdrvhost",
    "sihost",
    "ctfmon",
    "conhost",
    "audiodg",
    "wudfhost",
    "spoolsv",
    "taskmgr",
];

/// Windows service names (lowercased) that must never be stopped or disabled.
const PROTECTED_SERVICES: &[&str] = &[
    "vgc",
    "vgk",
    "beservice",
    "bedaisy",
    "easyanticheat",
    "easyanticheat_eos",
    "faceitservice",
    "eaanticheatservice",
    "npggsvc",
    "eseaclient",
    "rpcss",
    "dcomlaunch",
    "lsm",
    "samss",
    "eventlog",
    "bfe",
    "mpssvc",
    "dhcp",
    "dnscache",
    "nsi",
    "netprofm",
    "wlansvc",
    "plugplay",
    "power",
    "winmgmt",
    "cryptsvc",
    "trustedinstaller",
    "warp-svc",
];

/// Path fragments indicating a game or anti-cheat installation directory.
const PROTECTED_PATH_MARKERS: &[&str] = &[
    "riot vanguard",
    "easyanticheat",
    "battleye",
    "wellbia",
    "nprotect",
    "faceit",
    "gameguard",
    "xigncode",
];

/// Runtime context describing the active game session and user-protected executables.
#[derive(Debug, Clone, Default)]
pub struct ProtectedContext {
    pub game_pid: Option<u32>,
    pub game_exe: Option<String>,
    pub game_tree_pids: Vec<u32>,
    pub protected_folders: Vec<String>,
    pub user_protected: Vec<String>,
}

/// Evaluates whether a process or service is strictly off-limits for Guard modifications.
pub struct ProtectedList;

impl ProtectedList {
    /// Normalizes a process or service identifier (lowercased filename without trailing `.exe`).
    pub fn normalize_name(raw: &str) -> String {
        let base = raw
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(raw)
            .trim()
            .to_ascii_lowercase();
        base.strip_suffix(".exe").unwrap_or(&base).to_string()
    }

    /// Normalizes a filesystem path using lowercase forward slashes for prefix comparisons.
    pub fn normalize_path(raw: &str) -> String {
        raw.trim().replace('\\', "/").to_ascii_lowercase()
    }

    /// Returns true if an executable name/path/PID falls under hardcoded or user protection.
    pub fn is_protected_exe(
        exe_name: &str,
        full_path: Option<&str>,
        pid: Option<u32>,
        ctx: &ProtectedContext,
    ) -> bool {
        if let Some(p) = pid {
            if ctx.game_pid == Some(p) || ctx.game_tree_pids.contains(&p) {
                return true;
            }
        }
        let stem = Self::normalize_name(exe_name);
        if stem.is_empty() || stem == "memory compression" {
            return true;
        }
        if let Some(g_exe) = &ctx.game_exe {
            if Self::normalize_name(g_exe) == stem {
                return true;
            }
        }
        if ctx
            .user_protected
            .iter()
            .any(|u| Self::normalize_name(u) == stem)
        {
            return true;
        }
        if Self::matches_hardcoded_exe_stem(&stem) {
            return true;
        }
        if let Some(path) = full_path {
            let norm = Self::normalize_path(path);
            if PROTECTED_PATH_MARKERS.iter().any(|m| norm.contains(m)) {
                return true;
            }
            if ctx.protected_folders.iter().any(|folder| {
                let f = Self::normalize_path(folder);
                let f = f.trim_end_matches('/');
                !f.is_empty() && (norm == f || norm.starts_with(&format!("{f}/")))
            }) {
                return true;
            }
        }
        false
    }

    /// Returns true if a Windows service is protected or currently has active dependent services.
    pub fn is_protected_service(service_name: &str, active_dependents: &[String]) -> bool {
        if !active_dependents.is_empty() {
            return true;
        }
        let norm = Self::normalize_name(service_name);
        if norm.is_empty() {
            return true;
        }
        PROTECTED_SERVICES.contains(&norm.as_str()) || Self::matches_hardcoded_exe_stem(&norm)
    }

    fn matches_hardcoded_exe_stem(stem: &str) -> bool {
        PROTECTED_EXE_PREFIXES.iter().any(|p| {
            let lp = p.to_ascii_lowercase();
            stem == lp || stem.starts_with(&lp)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_anticheat_voice_vpn_and_system() {
        let ctx = ProtectedContext::default();
        for name in [
            "vgc.exe",
            "EasyAntiCheat_EOS.exe",
            "BEService.exe",
            "Discord.exe",
            "DiscordPTB.exe",
            "wireguard.exe",
            "lsass.exe",
            "svchost.exe",
        ] {
            assert!(
                ProtectedList::is_protected_exe(name, None, None, &ctx),
                "{name} must be protected"
            );
        }
        assert!(!ProtectedList::is_protected_exe(
            "OneDrive.exe",
            None,
            None,
            &ctx
        ));
    }

    #[test]
    fn anti_cheat_folder_marker_matches_suffixed_names() {
        let ctx = ProtectedContext::default();
        assert!(ProtectedList::is_protected_exe(
            "helper.exe",
            Some(r"C:\Program Files\EasyAntiCheat_EOS\helper.exe"),
            None,
            &ctx
        ));
        assert!(ProtectedList::is_protected_exe(
            "vgc.exe",
            Some(r"C:\Program Files\Riot Vanguard\vgc.exe"),
            None,
            &ctx
        ));
    }

    #[test]
    fn protected_folder_prefix_requires_a_separator() {
        let ctx = ProtectedContext {
            protected_folders: vec![r"D:\Games\MyTitle".into()],
            ..Default::default()
        };
        assert!(ProtectedList::is_protected_exe(
            "data.bin",
            Some(r"D:\Games\MyTitle\data.bin"),
            None,
            &ctx
        ));
        assert!(!ProtectedList::is_protected_exe(
            "data.bin",
            Some(r"D:\Games\MyTitle2\data.bin"),
            None,
            &ctx
        ));
    }

    #[test]
    fn protects_active_game_tree_and_folders() {
        let ctx = ProtectedContext {
            game_pid: Some(4120),
            game_exe: Some("mygame.exe".into()),
            game_tree_pids: vec![4120, 4199],
            protected_folders: vec![r"D:\Games\MyTitle".into()],
            user_protected: vec!["obs64.exe".into()],
        };
        assert!(ProtectedList::is_protected_exe("helper.exe", None, Some(4199), &ctx));
        assert!(ProtectedList::is_protected_exe(
            "updater.exe",
            Some(r"D:\Games\MyTitle\bin\updater.exe"),
            Some(9999),
            &ctx
        ));
        assert!(ProtectedList::is_protected_exe("obs64.exe", None, None, &ctx));
    }

    #[test]
    fn service_with_active_dependents_is_protected() {
        assert!(ProtectedList::is_protected_service(
            "DoSvc",
            &["SomeDependent".into()]
        ));
        assert!(!ProtectedList::is_protected_service("DoSvc", &[]));
        assert!(ProtectedList::is_protected_service("vgc", &[]));
    }
}
