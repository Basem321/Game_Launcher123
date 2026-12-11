// ETW session implementation, started only while telemetry is demanded.
use super::rates::NetBytes;
use super::sampler::{self, SamplerConfig};
use super::TelemetrySnapshot;
use crate::paths::log_msg;
use ferrisetw::parser::Parser;
use ferrisetw::provider::Provider;
use ferrisetw::schema_locator::SchemaLocator;
use ferrisetw::trace::UserTrace;
use ferrisetw::EventRecord;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

const TRACE_NAME: &str = "RadialGuardETW";
const KERNEL_NETWORK_GUID: &str = "7dd42a49-5329-4832-8dfd-43d979153a88";

pub(super) struct TelemetrySession {
    stop: Arc<AtomicBool>,
    trace: Option<UserTrace>,
    sampler: Option<JoinHandle<()>>,
}

impl TelemetrySession {
    /// Starts ETW kernel-network trace (cleaning up any stale session first) and 1s sampler.
    pub(super) fn start(
        log_path: PathBuf,
        active_game_exe: Arc<Mutex<Option<String>>>,
        snapshot: Arc<Mutex<TelemetrySnapshot>>,
        internet_target: [u8; 4],
        game_target: Option<[u8; 4]>,
        session_feed: Arc<crate::session_feed::SessionFeed>,
    ) -> Self {
        // Clean up any orphaned ETW session from a previous crash (M0 finding).
        let _ = Command::new("logman.exe")
            .args(["stop", TRACE_NAME, "-ets"])
            .output();

        let byte_map: Arc<Mutex<HashMap<u32, NetBytes>>> = Arc::new(Mutex::new(HashMap::new()));
        let byte_map_cb = Arc::clone(&byte_map);

        let provider = Provider::by_guid(KERNEL_NETWORK_GUID)
            .add_callback(
                move |record: &EventRecord, schema_locator: &SchemaLocator| {
                    // TCP v4/v6: 10/11 and 42/43. UDP v4: 26/27. UDP v6: 58/59 [VERIFY].
                    let Some(transport) = classify_event(record.event_id()) else {
                        return;
                    };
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
                    // BUG-016: never panic inside an ETW callback (release
                    // uses panic=abort); recover from a poisoned lock.
                    let mut map = byte_map_cb
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let entry = map.entry(pid).or_default();
                    match transport {
                        Transport::TcpRx => {
                            entry.tcp_rx = entry.tcp_rx.saturating_add(u64::from(size))
                        }
                        Transport::TcpTx => {
                            entry.tcp_tx = entry.tcp_tx.saturating_add(u64::from(size))
                        }
                        Transport::UdpRx => {
                            entry.udp_rx = entry.udp_rx.saturating_add(u64::from(size))
                        }
                        Transport::UdpTx => {
                            entry.udp_tx = entry.udp_tx.saturating_add(u64::from(size))
                        }
                    }
                },
            )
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
        let snap_bg = Arc::clone(&snapshot);
        let sampler = thread::spawn(move || {
            sampler::run_sampler(
                stop_bg,
                byte_map,
                snap_bg,
                active_game_exe,
                SamplerConfig {
                    internet_target,
                    game_target,
                },
                session_feed,
            );
        });

        Self {
            stop,
            trace,
            sampler: Some(sampler),
        }
    }

    pub(super) fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.trace.take() {
            let _ = t.stop();
        }
        if let Some(h) = self.sampler.take() {
            let _ = h.join();
        }
    }
}

enum Transport {
    TcpRx,
    TcpTx,
    UdpRx,
    UdpTx,
}

fn classify_event(event_id: u16) -> Option<Transport> {
    // Microsoft-Windows-Kernel-Network: 10/42 are TcpIp/DataSent, 11/43 are
    // DataRecv, 26/58 are UdpIp/DataSent and 27/59 are DataRecv. Sent bytes are
    // transmit and received bytes are receive; the two must not be swapped or a
    // pure download is reported as upload and the download ladder can never
    // reach the suspension stage.
    match event_id {
        10 | 42 => Some(Transport::TcpTx),
        11 | 43 => Some(Transport::TcpRx),
        26 | 58 => Some(Transport::UdpTx),
        27 | 59 => Some(Transport::UdpRx),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etw_event_ids_split_tcp_and_udp() {
        // Sent is transmit, received is receive.
        assert!(matches!(classify_event(10), Some(Transport::TcpTx)));
        assert!(matches!(classify_event(11), Some(Transport::TcpRx)));
        assert!(matches!(classify_event(42), Some(Transport::TcpTx)));
        assert!(matches!(classify_event(43), Some(Transport::TcpRx)));
        assert!(matches!(classify_event(26), Some(Transport::UdpTx)));
        assert!(matches!(classify_event(27), Some(Transport::UdpRx)));
        assert!(matches!(classify_event(58), Some(Transport::UdpTx)));
        assert!(matches!(classify_event(59), Some(Transport::UdpRx)));
        assert!(classify_event(12).is_none());
    }

    #[test]
    fn a_download_is_receive_heavy_not_transmit_heavy() {
        // Downloaded bytes arrive on DataRecv (11); they must land in rx so the
        // adaptive ladder can classify the process as download-heavy.
        let mut bytes = NetBytes::default();
        let transport = classify_event(11).unwrap();
        assert!(matches!(transport, Transport::TcpRx));
        bytes.tcp_rx = bytes.tcp_rx.saturating_add(3_000_000);
        assert!(bytes.rx() > bytes.tx());
    }
}
