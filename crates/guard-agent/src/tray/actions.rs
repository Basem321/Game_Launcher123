//! Tray actions for profile previews and requested network metrics.

use super::{show_msg, with_tray_state, TrayCtx};
use crate::pipe_client::send_request;
use radial_ipc::{Request, Response};
use windows::Win32::Foundation::HWND;

pub(super) fn show_dry_run(hwnd: HWND) {
    // BUG-041: read the CURRENT profile from live status, not the
    // startup-captured TrayCtx string (status refreshes update it).
    let profile = with_tray_state(|(st, fallback): &TrayCtx| {
        let current = st
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .profile
            .clone();
        if current.trim().is_empty() {
            fallback.clone()
        } else {
            current
        }
    })
    .unwrap_or_else(|| String::from("balanced"));
    match send_request(Request::DryRun { profile }) {
        Ok(Response::DryRunReport {
            would_touch,
            skipped,
            ..
        }) => {
            let mut text = format!("Would touch ({}):\n", would_touch.len());
            for item in &would_touch {
                text.push_str(&format!("  + {item}\n"));
            }
            if !skipped.is_empty() {
                text.push_str(&format!("\nSkipped ({}):\n", skipped.len()));
                for item in &skipped {
                    text.push_str(&format!("  ~ {item}\n"));
                }
            }
            show_msg(hwnd, "Radial Guard — Dry-Run Preview", &text);
        }
        Ok(Response::Error { msg, .. }) | Err(msg) => {
            show_msg(hwnd, "Radial Guard — Error", &msg);
        }
        _ => {}
    }
}

pub(super) fn show_telemetry(hwnd: HWND) {
    match send_request(Request::GetMetrics) {
        Ok(Response::Metrics {
            per_process_bps,
            ping_ms,
            diagnosis,
            suggestion,
        }) => {
            let mut text = format!(
                "Ping: {}\n",
                ping_ms.map_or_else(|| String::from("n/a"), |p| format!("{p:.1} ms"))
            );
            if let Some(d) = diagnosis {
                text.push_str(&format!("Status: {d}\n"));
            }
            if let Some(s) = suggestion {
                text.push_str(&format!("Suggestion: {s}\n"));
            }
            text.push_str(&format!(
                "\nTop Network Consumers ({}):\n",
                per_process_bps.len()
            ));
            for p in per_process_bps.iter().take(8) {
                text.push_str(&format!(
                    "  {} (pid {}): rx {:.1} / tx {:.1} kbps\n",
                    p.exe,
                    p.pid,
                    p.rx_bps as f64 / 1000.0,
                    p.tx_bps as f64 / 1000.0
                ));
            }
            show_msg(hwnd, "Radial Guard — Network Telemetry", &text);
        }
        Ok(Response::Error { msg, .. }) | Err(msg) => {
            show_msg(hwnd, "Radial Guard — Error", &msg);
        }
        _ => {}
    }
}
