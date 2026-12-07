//! Candidate scoring. The formula is intentionally simple and auditable:
//!
//! `score = tx_kbps * SCORE_TX_WEIGHT + rx_kbps * SCORE_RX_WEIGHT
//!        + memory_bonus + spike_bonus`
//!
//! `memory_bonus` comes from prior-session convictions/innocence, and
//! `spike_bonus` rewards a process whose creation correlates with the session
//! start (a likely bandwidth hog started by the launcher). Upload is weighted
//! 3x because bufferbloat on consumer links is upload-driven (M3).

use super::constants::{
    MIN_CANDIDATE_BPS, SCORE_RECENT_START_BONUS, SCORE_RECENT_START_MS, SCORE_RX_WEIGHT,
    SCORE_TX_WEIGHT,
};
use super::exclusions;
use super::flows;
use super::ladder::{self, LoadDirection};
use super::memory::{path_hash, AdaptiveMemory};
use super::signals::{filetime_to_unix_ms, ProcessSample, SessionSignals};

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub pid: u32,
    pub exe: String,
    pub full_path: String,
    pub start_time: u64,
    pub tx_bps: u64,
    pub rx_bps: u64,
    pub score: i64,
    pub load: LoadDirection,
    pub suspend_allowed: bool,
    pub tcp_only: bool,
    pub browser: bool,
}

impl Candidate {
    /// Stable identity used for cooldown/innocence bookkeeping.
    pub fn key(&self) -> String {
        format!(
            "{}|{}",
            self.exe.to_ascii_lowercase(),
            path_hash(&self.full_path)
        )
    }
}

fn spike_bonus(sample: &ProcessSample, session_started_unix_ms: u64) -> i64 {
    let Some(start) = sample.start_time else {
        return 0;
    };
    let started_ms = filetime_to_unix_ms(start);
    let distance = started_ms.abs_diff(session_started_unix_ms);
    if distance <= SCORE_RECENT_START_MS {
        SCORE_RECENT_START_BONUS
    } else {
        0
    }
}

pub fn score(
    sample: &ProcessSample,
    memory: &AdaptiveMemory,
    signals: &SessionSignals,
    now_unix_s: u64,
) -> i64 {
    let Some(path) = sample.full_path.as_deref() else {
        return i64::MIN;
    };
    let tx_kbps = i64::try_from(sample.tx_bps / 1_000).unwrap_or(i64::MAX);
    let rx_kbps = i64::try_from(sample.rx_bps / 1_000).unwrap_or(i64::MAX);
    let traffic = tx_kbps
        .saturating_mul(SCORE_TX_WEIGHT)
        .saturating_add(rx_kbps.saturating_mul(SCORE_RX_WEIGHT));
    traffic
        .saturating_add(memory.score_bonus(&sample.exe, path, now_unix_s))
        .saturating_add(spike_bonus(sample, signals.session_started_unix_ms))
}

/// Ranks eligible processes by score. One entry per executable (the busiest
/// instance wins) so an experiment never tries the same app twice.
pub fn rank(signals: &SessionSignals, memory: &AdaptiveMemory, now_unix_s: u64) -> Vec<Candidate> {
    let mut ranked: Vec<Candidate> = Vec::new();
    for sample in &signals.processes {
        let flow = flows::classify(
            &sample.exe,
            signals.game_exe.as_deref(),
            signals.launcher_exe.as_deref(),
        );
        if flow == flows::FlowClass::Game {
            continue;
        }
        let (tx_bps, rx_bps) = if flow == flows::FlowClass::LauncherTcp {
            (sample.tcp_tx_bps(), sample.tcp_rx_bps())
        } else {
            (sample.tx_bps, sample.rx_bps)
        };
        if tx_bps.saturating_add(rx_bps) < MIN_CANDIDATE_BPS {
            continue;
        }
        let Ok(permission) = exclusions::evaluate(sample, signals) else {
            continue;
        };
        if !permission.throttle {
            continue;
        }
        let (Some(start_time), Some(full_path)) = (sample.start_time, sample.full_path.clone())
        else {
            continue;
        };
        if memory.is_innocent(&sample.exe, &full_path, now_unix_s) {
            continue;
        }
        let mut accounted = sample.clone();
        accounted.tx_bps = tx_bps;
        accounted.rx_bps = rx_bps;
        let candidate = Candidate {
            pid: sample.pid,
            exe: sample.exe.clone(),
            full_path,
            start_time,
            tx_bps,
            rx_bps,
            score: score(&accounted, memory, signals, now_unix_s),
            load: ladder::direction(&accounted),
            suspend_allowed: permission.suspend,
            tcp_only: permission.tcp_only,
            browser: sample.is_browser,
        };
        match ranked
            .iter_mut()
            .find(|existing| existing.exe.eq_ignore_ascii_case(&candidate.exe))
        {
            Some(existing) if candidate.score > existing.score => *existing = candidate,
            Some(_) => {}
            None => ranked.push(candidate),
        }
    }
    ranked.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;
    use radial_core::guard::ProtectedContext;

    fn sample(pid: u32, exe: &str, tx: u64, rx: u64) -> ProcessSample {
        ProcessSample {
            pid,
            exe: exe.into(),
            tx_bps: tx,
            rx_bps: rx,
            start_time: Some(133_485_408_000_000_000),
            full_path: Some(format!(r"C:\Apps\{exe}")),
            in_active_session: true,
            ..Default::default()
        }
    }

    fn signals(processes: Vec<ProcessSample>) -> SessionSignals {
        SessionSignals {
            session_started_unix_ms: 1_704_067_200_000,
            protected: ProtectedContext {
                game_pid: Some(1),
                game_exe: Some("game.exe".into()),
                game_tree_pids: vec![1],
                ..Default::default()
            },
            game_exe: Some("game.exe".into()),
            launcher_exe: Some("RadialLauncher.exe".into()),
            processes,
            ..Default::default()
        }
    }

    #[test]
    fn upload_is_weighted_three_times_download() {
        let memory = AdaptiveMemory::default();
        let uploader = sample(10, "up.exe", 900_000, 0);
        let downloader = sample(11, "down.exe", 0, 900_000);
        let mut s = signals(vec![uploader.clone(), downloader.clone()]);
        s.session_started_unix_ms = 0;
        assert_eq!(score(&uploader, &memory, &s, 0), 2_700);
        assert_eq!(score(&downloader, &memory, &s, 0), 900);
    }

    #[test]
    fn game_is_never_ranked_and_launcher_is_tcp_only() {
        let mut launcher = sample(2, "RadialLauncher.exe", 9_000_000, 1_000_000);
        launcher.tx_udp_bps = 7_000_000;
        launcher.rx_udp_bps = 700_000;
        let s = signals(vec![
            sample(1, "game.exe", 9_000_000, 0),
            launcher,
            sample(3, "idle.exe", 10, 10),
            sample(4, "sync.exe", 900_000, 0),
        ]);
        let ranked = rank(&s, &AdaptiveMemory::default(), 0);
        assert_eq!(ranked.len(), 2);
        assert!(ranked.iter().all(|candidate| candidate.exe != "game.exe"));
        let launcher = ranked
            .iter()
            .find(|candidate| candidate.exe == "RadialLauncher.exe")
            .unwrap();
        assert!(launcher.tcp_only);
        assert!(!launcher.suspend_allowed);
        assert_eq!(launcher.tx_bps, 2_000_000);
        assert_eq!(launcher.rx_bps, 300_000);
    }

    #[test]
    fn deny_vpn_and_game_processes_never_surface_as_candidates() {
        let forbidden = [
            "game.exe",
            "vgc.exe",
            "EasyAntiCheat.exe",
            "BattlEye.exe",
            "MsMpEng.exe",
            "WireGuard.exe",
            "OpenVPN.exe",
            "Tailscale.exe",
            "ProtonVPN.exe",
            "NordVPN.exe",
            "v2ray.exe",
            "clash.exe",
            "sing-box.exe",
            "Shadowsocks.exe",
            "warp-svc.exe",
        ];
        let memory = AdaptiveMemory::default();
        for iteration in 0..200u32 {
            let name = forbidden[(iteration as usize) % forbidden.len()];
            let mut s = signals(vec![sample(
                100 + iteration,
                name,
                9_000_000 + u64::from(iteration),
                9_000_000,
            )]);
            s.protected.game_exe = Some("game.exe".into());
            let ranked = rank(&s, &memory, iteration.into());
            assert!(
                ranked.is_empty(),
                "{name} at 100% traffic appeared as a candidate"
            );
        }
    }

    #[test]
    fn one_entry_per_executable_and_highest_score_wins() {
        let s = signals(vec![
            sample(10, "sync.exe", 900_000, 0),
            sample(11, "sync.exe", 2_000_000, 0),
        ]);
        let ranked = rank(&s, &AdaptiveMemory::default(), 0);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].pid, 11);
    }

    #[test]
    fn prior_conviction_raises_rank_and_innocence_filters() {
        let mut memory = AdaptiveMemory::default();
        memory.record_conviction("small.exe", r"C:\Apps\small.exe", 100);
        let s = signals(vec![
            sample(10, "big.exe", 1_000_000, 0),
            sample(11, "small.exe", 900_000, 0),
        ]);
        let ranked = rank(&s, &memory, 100);
        assert_eq!(ranked[0].exe, "small.exe");

        memory.record_innocence("small.exe", r"C:\Apps\small.exe", 100);
        let ranked = rank(&s, &memory, 100);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].exe, "big.exe");
    }

    #[test]
    fn browser_suspend_flag_is_carried_into_the_candidate() {
        let mut browser = sample(10, "chrome.exe", 900_000, 0);
        browser.is_browser = true;
        let s = signals(vec![browser]);
        let ranked = rank(&s, &AdaptiveMemory::default(), 0);
        assert!(!ranked[0].suspend_allowed);
    }
}
