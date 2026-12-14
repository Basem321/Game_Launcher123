//! Pure bufferbloat diagnosis and throttle suggestion logic (Section 6.6 / M3).

use crate::guard::protected::{ProtectedContext, ProtectedList};

const SPIKE_DELTA_MS: f64 = 30.0;
const HOG_THRESHOLD_BPS: u64 = 200_000; // ~200 kbps
const MODERATE_TRAFFIC_BPS: u64 = 50_000; // ~50 kbps
const DEFAULT_SUGGESTED_KBPS: u32 = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BufferbloatKind {
    Healthy,
    LocalProcessHog {
        pid: u32,
        exe: String,
        total_bps: u64,
        suggested_kbps: u32,
    },
    RouterBufferbloat {
        single_exe: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BufferbloatAnalysis {
    pub kind: BufferbloatKind,
    pub diagnosis: String,
    pub suggestion: Option<String>,
}

/// Diagnoses latency spikes using baseline vs current ping and per-process bps `(pid, exe, rx_bps, tx_bps)`.
/// Never blames or suggests throttling the active game or any `ProtectedList` process.
pub fn analyze_bufferbloat(
    baseline_ping_ms: Option<f64>,
    current_ping_ms: Option<f64>,
    processes: &[(u32, String, u64, u64)],
    active_game_exe: Option<&str>,
) -> BufferbloatAnalysis {
    let (Some(base), Some(cur)) = (baseline_ping_ms, current_ping_ms) else {
        return BufferbloatAnalysis {
            kind: BufferbloatKind::Healthy,
            diagnosis: "Collecting ping baseline...".into(),
            suggestion: None,
        };
    };

    // BUG-053: non-finite samples are "unknown", never silently healthy
    // (NaN comparisons are all false and previously read as Healthy).
    if !base.is_finite() || !cur.is_finite() {
        return BufferbloatAnalysis {
            kind: BufferbloatKind::Healthy,
            diagnosis: "Ping measurement unavailable (non-finite sample)".into(),
            suggestion: None,
        };
    }
    let delta = cur - base;
    let is_spike = delta >= SPIKE_DELTA_MS || (base >= 10.0 && cur >= base * 1.5 && delta >= 15.0);
    if !is_spike {
        return BufferbloatAnalysis {
            kind: BufferbloatKind::Healthy,
            diagnosis: format!("Healthy (ping {cur:.1} ms vs baseline {base:.1} ms)"),
            suggestion: None,
        };
    }

    let prot_ctx = ProtectedContext {
        game_exe: active_game_exe.map(str::to_string),
        ..Default::default()
    };

    // Find highest non-protected background consumer.
    let mut top_unprotected: Option<(u32, &str, u64)> = None;
    let mut active_consumers = 0usize;
    let mut single_consumer_name: Option<String> = None;

    for (pid, exe, rx_bps, tx_bps) in processes {
        let total = rx_bps.saturating_add(*tx_bps);
        // BUG-053: protected/game processes never count as the
        // "single stream" a diagnosis may name.
        if *pid <= 4 || ProtectedList::is_protected_exe(exe, None, Some(*pid), &prot_ctx) {
            continue;
        }
        if total >= MODERATE_TRAFFIC_BPS {
            active_consumers += 1;
            if single_consumer_name.is_none() {
                single_consumer_name = Some(exe.clone());
            }
        }
        if top_unprotected.as_ref().is_none_or(|(_, _, b)| total > *b) {
            top_unprotected = Some((*pid, exe.as_str(), total));
        }
    }

    if let Some((pid, exe, total_bps)) = top_unprotected {
        if total_bps >= HOG_THRESHOLD_BPS {
            let mbps = total_bps as f64 / 1_000_000.0;
            return BufferbloatAnalysis {
                kind: BufferbloatKind::LocalProcessHog {
                    pid,
                    exe: exe.to_string(),
                    total_bps,
                    suggested_kbps: DEFAULT_SUGGESTED_KBPS,
                },
                diagnosis: format!(
                    "Local hog detected: {exe} (PID {pid}) using {mbps:.2} Mbps; ping +{delta:.0} ms ({cur:.0} vs {base:.0} ms)"
                ),
                suggestion: Some(format!(
                    "Suggest throttling {exe} to {DEFAULT_SUGGESTED_KBPS} kbps (user approval required)"
                )),
            };
        }
    }

    let single_exe = if active_consumers == 1 {
        single_consumer_name
    } else {
        None
    };
    BufferbloatAnalysis {
        kind: BufferbloatKind::RouterBufferbloat {
            single_exe: single_exe.clone(),
        },
        diagnosis: format!(
            "Router bufferbloat suspected: ping +{delta:.0} ms ({cur:.0} vs {base:.0} ms){}",
            single_exe
                .as_deref()
                .map(|e| format!(" under single stream ({e})"))
                .unwrap_or_default()
        ),
        suggestion: Some("Enable SQM/QoS on router or cap background download rate".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_when_ping_near_baseline() {
        let res = analyze_bufferbloat(
            Some(50.0),
            Some(58.0),
            &[(1234, "chrome.exe".into(), 100_000, 10_000)],
            None,
        );
        assert_eq!(res.kind, BufferbloatKind::Healthy);
        assert!(res.suggestion.is_none());
    }

    #[test]
    fn identifies_known_background_hog_and_suggests_throttle() {
        let res = analyze_bufferbloat(
            Some(50.0),
            Some(145.0),
            &[
                (4000, "steam.exe".into(), 12_000_000, 200_000),
                (5000, "game.exe".into(), 120_000, 40_000),
            ],
            Some("game.exe"),
        );
        assert_eq!(
            res.kind,
            BufferbloatKind::LocalProcessHog {
                pid: 4000,
                exe: "steam.exe".into(),
                total_bps: 12_200_000,
                suggested_kbps: DEFAULT_SUGGESTED_KBPS,
            }
        );
        assert!(res.suggestion.unwrap().contains("steam.exe"));
    }

    #[test]
    fn never_blames_active_game_or_protected_voice_app() {
        let res = analyze_bufferbloat(
            Some(40.0),
            Some(120.0),
            &[
                (
                    5000,
                    "VALORANT-Win64-Shipping.exe".into(),
                    2_000_000,
                    500_000,
                ),
                (6000, "Discord.exe".into(), 800_000, 300_000),
            ],
            Some("VALORANT-Win64-Shipping.exe"),
        );
        assert!(matches!(
            res.kind,
            BufferbloatKind::RouterBufferbloat { .. }
        ));
    }

    #[test]
    fn detects_router_bufferbloat_on_single_moderate_stream() {
        let res = analyze_bufferbloat(
            Some(40.0),
            Some(110.0),
            &[(7000, "curl.exe".into(), 100_000, 10_000)],
            None,
        );
        assert_eq!(
            res.kind,
            BufferbloatKind::RouterBufferbloat {
                single_exe: Some("curl.exe".into())
            }
        );
    }
}
