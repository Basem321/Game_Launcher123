//! Worker-thread loop for `DiscoveryWorkerManager`: runs one
//! provider at a time under `catch_unwind` and drives the
//! Idle/Busy/Retiring/Dead slot lifecycle (see the manager
//! module docs for the state machine).

use super::{CancelGuard, ProviderResult, SlotState, WorkerOutcome, WorkerRequest};
use crate::providers::GameProvider;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub(super) fn run_worker(
    provider: Box<dyn GameProvider + Send>,
    rx: mpsc::Receiver<WorkerRequest>,
    worker_state: Arc<Mutex<SlotState>>,
    worker_cancel: Arc<Mutex<Option<Arc<std::sync::atomic::AtomicBool>>>>,
) {
    while let Ok(req) = rx.recv() {
        if let Ok(mut guard) = worker_cancel.lock() {
            *guard = Some(Arc::clone(&req.cancel));
        }
        let _cancel_guard = CancelGuard {
            slot: Arc::clone(&worker_cancel),
        };
        let started = Instant::now();
        let outcome = match catch_unwind(AssertUnwindSafe(|| {
            provider.discover_cancellable(&req.cancel)
        })) {
            Ok(games) => WorkerOutcome::Ok(games),
            Err(_) => WorkerOutcome::Panicked,
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let panicked = matches!(outcome, WorkerOutcome::Panicked);
        // Transition BEFORE delivering the result: a caller
        // that acts on the result immediately can never
        // dispatch into a worker that is still marked Busy
        // by a finished (or panicked) execution. Retiring
        // (not Dead) until the thread actually exits keeps
        // the replacement rule strict.
        if let Ok(mut guard) = worker_state.lock() {
            *guard = if panicked {
                SlotState::Retiring
            } else {
                SlotState::Idle
            };
        }
        let _ = req.result_tx.send(ProviderResult {
            generation: req.generation,
            elapsed_ms,
            outcome,
        });
        if panicked {
            if let Ok(mut guard) = worker_state.lock() {
                *guard = SlotState::Dead;
            }
            break;
        }
    }
}
