//! Hard exclusions evaluated before scoring. The Deny List always wins, and
//! every uncertain identity fails closed (no action).

use super::signals::{ProcessSample, SessionSignals};
use radial_core::guard::ProtectedList;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionReason {
    Empty,
    DenyList,
    GameProcess,
    UserProtected,
    ForegroundOwner,
    AudioSession,
    SystemService,
    OtherSession,
    SecurityTool,
    TunnelOwner,
    UnverifiableIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permission {
    pub throttle: bool,
    pub suspend: bool,
    /// Launcher traffic is throttled on TCP only; its game UDP is untouched.
    pub tcp_only: bool,
}

const SECURITY_TOOL_PREFIXES: &[&str] = &[
    "msmpeng",
    "nissrv",
    "mpcmdrun",
    "mssense",
    "securityhealth",
    "avp",
    "kavfs",
    "bdagent",
    "ekrn",
    "sophos",
    "clamd",
    "csfalconservice",
    "sentinelagent",
];

const TUNNEL_OWNER_PREFIXES: &[&str] = &[
    "openvpn",
    "wireguard",
    "tailscale",
    "zerotier",
    "cloudflare-warp",
    "warp-svc",
    "mullvad",
    "protonvpn",
    "nordvpn",
    "expressvpn",
    "hamachi",
    "wintun",
    "tap-windows",
    "v2ray",
    "xray",
    "clash",
    "netmod",
    "shadowsocks",
    "ss-local",
    "sing-box",
    "singbox",
    "hiddify",
    "nekoray",
    "nekobox",
    "tun2socks",
    "wireproxy",
];

const BROWSER_STEMS: &[&str] = &[
    "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "iexplore",
];

pub fn is_browser_exe(exe: &str) -> bool {
    let stem = ProtectedList::normalize_name(exe);
    BROWSER_STEMS.contains(&stem.as_str())
}

fn matches_prefix(stem: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| stem == *prefix || stem.starts_with(prefix))
}

/// Shipped tunnel/VPN owner list. A malformed or empty file falls back to the
/// hardcoded conservative list so exclusions never weaken.
const TUNNEL_PROCESSES_JSON: &str = include_str!("../../../../assets/data/tunnel_processes.json");

fn tunnel_prefixes() -> &'static Vec<String> {
    static PREFIXES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    PREFIXES.get_or_init(|| {
        let mut prefixes: Vec<String> = serde_json::from_str::<Vec<String>>(TUNNEL_PROCESSES_JSON)
            .unwrap_or_default()
            .into_iter()
            .map(|name| ProtectedList::normalize_name(&name))
            .filter(|name| !name.is_empty())
            .collect();
        if prefixes.is_empty() {
            prefixes = TUNNEL_OWNER_PREFIXES
                .iter()
                .map(|prefix| (*prefix).to_string())
                .collect();
        }
        prefixes
    })
}

fn is_tunnel_owner(stem: &str) -> bool {
    tunnel_prefixes()
        .iter()
        .any(|prefix| stem == prefix || stem.starts_with(prefix.as_str()))
}

/// Evaluates one process. `Err` means never touch it for any action.
pub fn evaluate(
    sample: &ProcessSample,
    signals: &SessionSignals,
) -> Result<Permission, ExclusionReason> {
    let stem = ProtectedList::normalize_name(&sample.exe);
    if sample.pid == 0 || stem.is_empty() {
        return Err(ExclusionReason::Empty);
    }
    let pctx = &signals.protected;
    if pctx.game_pid == Some(sample.pid) || pctx.game_tree_pids.contains(&sample.pid) {
        return Err(ExclusionReason::GameProcess);
    }
    if ProtectedList::is_protected_exe(
        &sample.exe,
        sample.full_path.as_deref(),
        Some(sample.pid),
        pctx,
    ) {
        if pctx
            .game_exe
            .as_deref()
            .is_some_and(|game| ProtectedList::normalize_name(game) == stem)
            || pctx
                .user_protected
                .iter()
                .any(|user| ProtectedList::normalize_name(user) == stem)
        {
            return Err(
                if pctx
                    .game_exe
                    .as_deref()
                    .is_some_and(|game| ProtectedList::normalize_name(game) == stem)
                {
                    ExclusionReason::GameProcess
                } else {
                    ExclusionReason::UserProtected
                },
            );
        }
        return Err(ExclusionReason::DenyList);
    }
    if sample.start_time.is_none() || sample.full_path.as_deref().is_none_or(str::is_empty) {
        return Err(ExclusionReason::UnverifiableIdentity);
    }
    if sample.is_foreground {
        return Err(ExclusionReason::ForegroundOwner);
    }
    if sample.has_audio {
        return Err(ExclusionReason::AudioSession);
    }
    if sample.is_service {
        return Err(ExclusionReason::SystemService);
    }
    if !sample.in_active_session {
        return Err(ExclusionReason::OtherSession);
    }
    if signals
        .launcher_exe
        .as_deref()
        .is_some_and(|launcher| ProtectedList::normalize_name(launcher) == stem)
    {
        return Ok(Permission {
            throttle: true,
            suspend: false,
            tcp_only: true,
        });
    }
    if matches_prefix(&stem, SECURITY_TOOL_PREFIXES) {
        return Err(ExclusionReason::SecurityTool);
    }
    if is_tunnel_owner(&stem) {
        return Err(ExclusionReason::TunnelOwner);
    }
    if sample.is_browser {
        // A browser may be throttled, but only its proven network service may
        // be suspended.
        return Ok(Permission {
            throttle: true,
            suspend: sample.browser_network_service,
            tcp_only: false,
        });
    }
    Ok(Permission {
        throttle: true,
        suspend: true,
        tcp_only: false,
    })
}

/// One query for the UI: why this PID is not eligible, if it was observed.
/// The Guard panel can call this without exposing any process handle.
#[allow(dead_code)]
pub fn why_excluded(signals: &SessionSignals, pid: u32) -> Option<ExclusionReason> {
    let sample = signals.processes.iter().find(|sample| sample.pid == pid)?;
    evaluate(sample, signals).err()
}

#[cfg(test)]
#[path = "exclusions_tests.rs"]
mod tests;
