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

    /// Normalizes a filesystem path for prefix comparisons (BUG-028):
    /// lowercase forward slashes, `\\?\` prefixes removed, duplicate
    /// separators and `.` dropped, `..` resolved lexically. This is a
    /// lexical normalization only — symlinks/junctions and 8.3 names
    /// are NOT resolved (callers needing that must canonicalize first
    /// via the filesystem), which is why path-based protections remain
    /// defense-in-depth behind the name-based deny list.
    pub fn normalize_path(raw: &str) -> String {
        let lowered = raw.trim().replace('\\', "/").to_ascii_lowercase();
        let stripped = lowered
            .strip_prefix("//?/unc/")
            .map(|rest| format!("//{rest}"))
            .or_else(|| lowered.strip_prefix("//?/").map(str::to_owned))
            .unwrap_or(lowered);
        let absolute = stripped.starts_with('/');
        let mut parts: Vec<&str> = Vec::new();
        for part in stripped.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    // Never pop a drive-root component like "c:".
                    if parts.last().is_some_and(|last| !last.ends_with(':')) {
                        parts.pop();
                    }
                }
                other => parts.push(other),
            }
        }
        let joined = parts.join("/");
        if absolute && !joined.starts_with("//") {
            format!("/{joined}")
        } else {
            joined
        }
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
            // BUG-029: also match the 8.3 short form of long protected
            // stems (svchost -> svchos~1) so short-name spellings of the
            // same binary cannot bypass the deny list.
            let short_alias = if lp.len() >= 7 {
                format!("{}~1", &lp[..6])
            } else {
                String::new()
            };
            stem == lp || stem.starts_with(&lp) || (!short_alias.is_empty() && stem == short_alias)
        })
    }
}

#[cfg(test)]
#[path = "protected_tests.rs"]
mod tests;
