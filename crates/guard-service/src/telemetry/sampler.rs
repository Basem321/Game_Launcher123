//! 1 s telemetry sampler. Runs only while a game session is active; computes
//! RTT medians, network diagnostics, and per-process adaptive inputs.

use super::probes;
use super::process_probe;
use super::rates::{AveragedBytes, NetBytes, RateHistory};
use super::TelemetrySnapshot;
use crate::adaptive::constants::{BPS_AVG_SECS, RTT_MEDIAN_WINDOW, RTT_SAMPLE_INTERVAL_MS};
use crate::adaptive::exclusions;
use crate::adaptive::signals::{MedianWindow, ProcessSample, SessionSignals};
use radial_core::guard::analyze_bufferbloat;
use radial_ipc::ProcessBps;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Static inputs resolved once when the telemetry session starts.
pub(super) struct SamplerConfig {
    pub internet_target: [u8; 4],
    pub game_target: Option<[u8; 4]>,
}

const MAX_STATUS_ROWS: usize = 12;
const MAX_ADAPTIVE_PROCESSES: usize = 16;
const SERVICE_REFRESH_TICKS: u32 = 30;

pub(super) fn run_sampler(
    stop: Arc<AtomicBool>,
    byte_map: Arc<Mutex<HashMap<u32, NetBytes>>>,
    snapshot: Arc<Mutex<TelemetrySnapshot>>,
    active_game_exe: Arc<Mutex<Option<String>>>,
    config: SamplerConfig,
    session_feed: Arc<crate::session_feed::SessionFeed>,
) {
    let mut history = RateHistory::new(BPS_AVG_SECS);
    let mut gateway_window = MedianWindow::new(RTT_MEDIAN_WINDOW);
    let mut internet_window = MedianWindow::new(RTT_MEDIAN_WINDOW);
    let mut game_window = MedianWindow::new(RTT_MEDIAN_WINDOW);
    let mut session_baseline: Option<f64> = None;
    let mut env_signature: Option<u64> = None;
    let mut services: HashSet<u32> = HashSet::new();
    let mut service_ticks = 0u32;
    let mut last_drain: Option<Instant> = None;

    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(RTT_SAMPLE_INTERVAL_MS));
        if stop.load(Ordering::Relaxed) {
            break;
        }

        let drained: HashMap<u32, NetBytes> = {
            let mut guard = byte_map
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *guard)
        };
        // BUG-015: measure the real drain interval — ticks stretch
        // under ICMP timeouts, and rates must divide by elapsed time.
        let drain_now = Instant::now();
        let interval_secs = last_drain
            .map(|t| drain_now.duration_since(t).as_secs_f64())
            .unwrap_or(1.0)
            .clamp(0.05, 30.0);
        last_drain = Some(drain_now);
        let rates = history.push(&drained, interval_secs);
        let names = snapshot_proc_names();

        let env = probes::network_environment();
        let route_changed = env_signature.is_some_and(|signature| signature != env.signature);
        env_signature = Some(env.signature);

        let gateway_ms = env.gateway_ipv4.and_then(probes::icmp_ping_ms);
        let internet_ms = probes::icmp_ping_ms(config.internet_target);
        let game_ms = config.game_target.and_then(probes::icmp_ping_ms);
        for (window, value) in [
            (&mut gateway_window, gateway_ms),
            (&mut internet_window, internet_ms),
            (&mut game_window, game_ms),
        ] {
            if let Some(value) = value {
                window.push(value);
            }
        }
        if let Some(ping) = internet_ms {
            session_baseline = Some(session_baseline.map_or(ping, |base| base.min(ping)));
        }

        // Session-0 isolation: this service cannot see the interactive session's
        // audio sessions or foreground window, so a fresh agent report replaces
        // the local probe entirely. An empty report means the user's desktop has
        // no foreground window or audio session; it must not fall back to the
        // service desktop, whose window belongs to session 0.
        let active_session = process_probe::active_console_session();
        let agent_context = session_feed.snapshot(Some(active_session), Instant::now());
        // BUG-010: with no fresh agent report the foreground/audio state
        // is UNKNOWN. The session-0 desktop probes are deliberately not
        // used as a fallback (they cannot see the interactive session);
        // exclusions receive known=false and forbid suspension instead.
        let session_context_known = agent_context.is_some();
        let (foreground, audio) = match &agent_context {
            Some(context) => (
                context.foreground_pid,
                context.audio_pids.iter().copied().collect::<HashSet<u32>>(),
            ),
            None => (None, HashSet::new()),
        };
        if service_ticks == 0 {
            services = process_probe::service_pids();
        }
        service_ticks = (service_ticks + 1) % SERVICE_REFRESH_TICKS;
        let mut status: Vec<ProcessBps> = drained
            .iter()
            .filter(|(_, bytes)| bytes.total() > 0)
            .map(|(pid, bytes)| {
                let averaged = rates.get(pid).copied().unwrap_or_default();
                ProcessBps {
                    pid: *pid,
                    exe: exe_name(&names, *pid),
                    rx_bps: bytes.rx().saturating_mul(8),
                    tx_bps: bytes.tx().saturating_mul(8),
                    rx_udp_bps: bytes.udp_rx.saturating_mul(8),
                    tx_udp_bps: bytes.udp_tx.saturating_mul(8),
                    rx_3s_bps: averaged.avg_3s.rx().saturating_mul(8),
                    tx_3s_bps: averaged.avg_3s.tx().saturating_mul(8),
                    rx_10s_bps: averaged.avg_10s.rx().saturating_mul(8),
                    tx_10s_bps: averaged.avg_10s.tx().saturating_mul(8),
                }
            })
            .collect();
        status.sort_by_key(|row| std::cmp::Reverse(row.rx_bps.saturating_add(row.tx_bps)));
        status.truncate(MAX_STATUS_ROWS);

        let mut ranked: Vec<(u32, AveragedBytes)> = rates
            .iter()
            .filter(|(_, averaged)| averaged.avg_10s.total() > 0)
            .map(|(pid, averaged)| (*pid, *averaged))
            .collect();
        ranked.sort_by_key(|(_, averaged)| std::cmp::Reverse(averaged.avg_3s.total()));

        let processes: Vec<ProcessSample> = ranked
            .iter()
            .take(MAX_ADAPTIVE_PROCESSES)
            .map(|(pid, averaged)| {
                let exe = exe_name(&names, *pid);
                let identity = process_probe::identity(*pid);
                let is_browser = exclusions::is_browser_exe(&exe);
                ProcessSample {
                    pid: *pid,
                    exe,
                    tx_bps: averaged.avg_3s.tx().saturating_mul(8),
                    rx_bps: averaged.avg_3s.rx().saturating_mul(8),
                    tx_udp_bps: averaged.avg_3s.udp_tx.saturating_mul(8),
                    rx_udp_bps: averaged.avg_3s.udp_rx.saturating_mul(8),
                    start_time: identity.start_time,
                    full_path: identity.full_path,
                    is_foreground: foreground == Some(*pid),
                    has_audio: audio.contains(pid),
                    is_service: services.contains(pid) || identity.session_id == Some(0),
                    in_active_session: identity
                        .session_id
                        .is_some_and(|session| session == active_session),
                    is_browser,
                    browser_network_service: is_browser
                        && process_probe::is_browser_network_service(
                            identity.command_line.as_deref(),
                        ),
                }
            })
            .collect();

        let game_exe = active_game_exe
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let analysis_rows: Vec<(u32, String, u64, u64)> = status
            .iter()
            .map(|row| (row.pid, row.exe.clone(), row.rx_bps, row.tx_bps))
            .collect();
        let analysis = analyze_bufferbloat(
            session_baseline,
            internet_ms,
            &analysis_rows,
            game_exe.as_deref(),
        );

        let adaptive = SessionSignals {
            gateway_ms,
            internet_ms,
            game_ms,
            internet_median_ms: internet_window.median(),
            gateway_median_ms: gateway_window.median(),
            tunnel_detected: env.tunnel_detected,
            route_changed,
            dns_present: env.dns_present,
            on_ac_power: probes::on_ac_power(),
            active_interface: env.active_interface,
            game_exe: game_exe.clone(),
            launcher_exe: None,
            session_started_unix_ms: 0,
            protected: Default::default(),
            processes,
            session_context_known,
        };

        let mut snap = snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        snap.per_process_bps = status;
        snap.ping_ms = internet_ms;
        snap.baseline_ping_ms = session_baseline;
        snap.diagnosis = Some(analysis.diagnosis);
        snap.suggestion = analysis.suggestion;
        snap.adaptive = adaptive;
    }
}

fn exe_name(names: &HashMap<u32, String>, pid: u32) -> String {
    names
        .get(&pid)
        .cloned()
        .unwrap_or_else(|| format!("pid:{pid}"))
}

fn snapshot_proc_names() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return map;
    };
    if snap == INVALID_HANDLE_VALUE {
        return map;
    }
    struct SnapGuard(HANDLE);
    impl Drop for SnapGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let _guard = SnapGuard(snap);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            map.insert(
                entry.th32ProcessID,
                String::from_utf16_lossy(&entry.szExeFile[..len]),
            );
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    map
}
