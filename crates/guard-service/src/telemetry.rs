//! ETW per-process network bandwidth + ICMP ping monitor + bufferbloat analyzer.

use crate::paths::log_msg;
use ferrisetw::parser::Parser;
use ferrisetw::provider::Provider;
use ferrisetw::schema_locator::SchemaLocator;
use ferrisetw::trace::UserTrace;
use ferrisetw::EventRecord;
use radial_core::guard::analyze_bufferbloat;
use radial_ipc::ProcessBps;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::NetworkManagement::IpHelper::{
    IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

const TRACE_NAME: &str = "RadialGuardETW";
const KERNEL_NETWORK_GUID: &str = "7dd42a49-5329-4832-8dfd-43d979153a88";

#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub per_process_bps: Vec<ProcessBps>,
    pub ping_ms: Option<f64>,
    pub baseline_ping_ms: Option<f64>,
    pub diagnosis: Option<String>,
    pub suggestion: Option<String>,
}

pub struct TelemetryHandle {
    stop: Arc<AtomicBool>,
    trace: Option<UserTrace>,
    sampler: Option<JoinHandle<()>>,
    pub snapshot: Arc<Mutex<TelemetrySnapshot>>,
}

impl TelemetryHandle {
    /// Starts ETW kernel-network trace (cleaning up any stale session first) and 1s sampler.
    pub fn start(log_path: PathBuf, active_game_exe: Arc<Mutex<Option<String>>>) -> Self {
        // Clean up any orphaned ETW session from a previous crash (M0 finding).
        let _ = Command::new("logman.exe")
            .args(["stop", TRACE_NAME, "-ets"])
            .output();

        let byte_map: Arc<Mutex<HashMap<u32, (u64, u64)>>> = Arc::new(Mutex::new(HashMap::new()));
        let byte_map_cb = Arc::clone(&byte_map);

        let provider = Provider::by_guid(KERNEL_NETWORK_GUID)
            .add_callback(move |record: &EventRecord, schema_locator: &SchemaLocator| {
                let eid = record.event_id();
                if !matches!(eid, 10 | 11 | 26 | 27 | 42 | 43) {
                    return;
                }
                let Ok(schema) = schema_locator.event_schema(record) else {
                    return;
                };
                let parser = Parser::create(record, &schema);
                let size: u32 = parser.try_parse("size").unwrap_or(0);
                if size == 0 {
                    return;
                }
                // M0 finding: inbound DPC events report record.process_id() == 4; read payload PID first.
                let pid: u32 = parser
                    .try_parse::<u32>("PID")
                    .unwrap_or_else(|_| record.process_id());
                let mut map = byte_map_cb.lock().unwrap();
                let entry = map.entry(pid).or_insert((0, 0));
                if matches!(eid, 10 | 26 | 42) {
                    entry.0 = entry.0.saturating_add(u64::from(size));
                } else {
                    entry.1 = entry.1.saturating_add(u64::from(size));
                }
            })
            .build();

        let trace = match UserTrace::new()
            .named(String::from(TRACE_NAME))
            .enable(provider)
            .start_and_process()
        {
            Ok(t) => Some(t),
            Err(e) => {
                log_msg(&log_path, &format!("ETW start failed (non-fatal): {e:?}"));
                None
            }
        };

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let snapshot = Arc::new(Mutex::new(TelemetrySnapshot::default()));
        let snap_bg = Arc::clone(&snapshot);

        let sampler = thread::spawn(move || {
            let mut recent_pings: VecDeque<f64> = VecDeque::with_capacity(30);
            while !stop_bg.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(1));
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }

                let drained: HashMap<u32, (u64, u64)> = {
                    let mut guard = byte_map.lock().unwrap();
                    std::mem::take(&mut *guard)
                };

                let proc_names = snapshot_proc_names();
                let mut rows: Vec<(u32, String, u64, u64)> = drained
                    .into_iter()
                    .filter(|(_, (tx, rx))| *tx > 0 || *rx > 0)
                    .map(|(pid, (tx, rx))| {
                        let exe = proc_names
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| format!("pid:{pid}"));
                        (pid, exe, rx.saturating_mul(8), tx.saturating_mul(8))
                    })
                    .collect();

                rows.sort_by_key(|a| std::cmp::Reverse(a.2 + a.3));
                rows.truncate(12);

                let ping_ms = icmp_ping_ms([1, 1, 1, 1]).or_else(|| icmp_ping_ms([8, 8, 8, 8]));
                if let Some(p) = ping_ms {
                    if recent_pings.len() >= 30 {
                        recent_pings.pop_front();
                    }
                    recent_pings.push_back(p);
                }

                let baseline = recent_pings
                    .iter()
                    .copied()
                    .reduce(f64::min);

                let game_exe = active_game_exe.lock().unwrap().clone();
                let analysis = analyze_bufferbloat(baseline, ping_ms, &rows, game_exe.as_deref());

                let per_process_bps = rows
                    .into_iter()
                    .map(|(pid, exe, rx_bps, tx_bps)| ProcessBps {
                        pid,
                        exe,
                        rx_bps,
                        tx_bps,
                    })
                    .collect();

                let mut snap = snap_bg.lock().unwrap();
                snap.per_process_bps = per_process_bps;
                snap.ping_ms = ping_ms;
                snap.baseline_ping_ms = baseline;
                snap.diagnosis = Some(analysis.diagnosis);
                snap.suggestion = analysis.suggestion;
            }
        });

        Self {
            stop,
            trace,
            sampler: Some(sampler),
            snapshot,
        }
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.trace.take() {
            let _ = t.stop();
        }
        if let Some(h) = self.sampler.take() {
            let _ = h.join();
        }
    }
}

fn icmp_ping_ms(ipv4: [u8; 4]) -> Option<f64> {
    let handle = unsafe { IcmpCreateFile() }.ok()?;
    struct IcmpGuard(HANDLE);
    impl Drop for IcmpGuard {
        fn drop(&mut self) {
            unsafe { let _ = IcmpCloseHandle(self.0); }
        }
    }
    let _g = IcmpGuard(handle);

    let send_data = [0x61u8; 32];
    let reply_size = std::mem::size_of::<ICMP_ECHO_REPLY>() + send_data.len() + 16;
    let mut reply_buf = vec![0u8; reply_size];
    let dest_addr = u32::from_le_bytes(ipv4);

    let count = unsafe {
        IcmpSendEcho(
            handle,
            dest_addr,
            send_data.as_ptr() as *const c_void,
            send_data.len() as u16,
            None,
            reply_buf.as_mut_ptr() as *mut c_void,
            reply_size as u32,
            1000,
        )
    };
    if count == 0 {
        return None;
    }
    let reply = unsafe { &*(reply_buf.as_ptr() as *const ICMP_ECHO_REPLY) };
    if reply.Status == 0 {
        Some(f64::from(reply.RoundTripTime))
    } else {
        None
    }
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
            unsafe { let _ = CloseHandle(self.0); }
        }
    }
    let _g = SnapGuard(snap);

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
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            map.insert(entry.th32ProcessID, name);
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    map
}
