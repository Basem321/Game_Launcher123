//! Deactivate retry and service-state refresh for the detector runner.

use super::runner::ActivateBackoff;
use crate::detector::AgentStatus;
use crate::pipe_client::send_request;
use radial_ipc::{Request, Response};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// One Deactivate attempt (BUG-023): success clears status + backoff;
/// failure schedules the next bounded retry instead of dropping it.
pub(super) fn retry_deactivate(
    status: &Arc<Mutex<AgentStatus>>,
    deactivate_backoff: &mut ActivateBackoff,
    now: Instant,
) {
    match send_request(Request::Off) {
        Ok(Response::Ack { message }) => {
            deactivate_backoff.reset();
            let mut state = status
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.active = false;
            state.game_exe = None;
            state.last_note = Some(message);
            drop(state);
            refresh_service_state(status);
        }
        Ok(Response::Error { msg, .. }) | Err(msg) => {
            deactivate_backoff.record_failure(now);
            status
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .last_note = Some(format!("Deactivate failed: {msg}"));
            refresh_service_state(status);
        }
        _ => {
            deactivate_backoff.record_failure(now);
        }
    }
}

pub(super) fn refresh_service_state(status: &Arc<Mutex<AgentStatus>>) {
    if let Ok(Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        ..
    }) = send_request(Request::Status)
    {
        if let Ok(mut state) = status.lock() {
            state.active = active;
            state.rollback_pending = rollback_pending;
            state.game_exe = game_exe;
            if let Some(profile) = profile {
                state.profile = profile;
            }
            state.last_note =
                rollback_pending.then(|| "Rollback pending; run guard-cli recover".into());
        }
    }
}
