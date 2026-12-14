//! Worker-thread loop for `DiscoveryWorkerManager`: runs one
//! provider at a time under `catch_unwind` and drives the
//! Idle/Busy/Retiring/Dead slot lifecycle (see the manager
//! module docs for the state machine and shutdown protocol).
//!
//! Start-boundary rule: after receiving a request the worker
//! checks the manager lifecycle under its mutex. If shutdown has
//! linearized, the provider is NOT invoked — the request is
//! answered `Cancelled` (its cancel handle was registered by
//! dispatch before publish, so shutdown has already signalled
//! it). If still accepting, the request has logically started:
//! it executes (observing cancellation cooperatively) even if
//! shutdown begins immediately afterwards.

use super::{Lifecycle, ProviderResult, SlotState, WorkerOutcome, WorkerRequest};
use crate::providers::GameProvider;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(test)]
type RecvGateHook = Arc<dyn Fn(&str) + Send + Sync>;

#[cfg(test)]
static RECV_GATE_HOOK: Mutex<Option<RecvGateHook>> = Mutex::new(None);

/// Test-only hook invoked once when a worker thread starts,
/// before it receives anything. Lets deterministic shutdown
/// tests hold a worker before it consumes its mailbox while the
/// production lifecycle protocol runs unchanged.
#[cfg(test)]
pub(super) fn set_recv_gate_hook_for_test(hook: Option<RecvGateHook>) {
    let mut guard = RECV_GATE_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = hook;
}

/// Clears THIS request's cancellation registration on drop,
/// including abnormal exits. Identity-checked (Approach B): the
/// slot is cleared only if it still holds this request's exact
/// `Arc<AtomicBool>` — a successor request B registered by
/// dispatch after this worker went `Idle` can never be erased by
/// request A's late cleanup. The worker additionally drops the
/// guard explicitly BEFORE the `Idle` transition and result send
/// (Approach A), so by the time any successor can register, this
/// registration is already gone; the identity check covers any
/// residual path (e.g. unwinding).
struct CancelGuard {
    slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    expected: Arc<AtomicBool>,
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.slot.lock() {
            if guard
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &self.expected))
            {
                *guard = None;
            }
        }
    }
}

#[cfg(test)]
static POST_SEND_HOOK: Mutex<Option<RecvGateHook>> = Mutex::new(None);

/// Test-only hook invoked on the worker right after a result is
/// sent (and, in the fixed lifecycle, after this request's
/// cancel guard has already been dropped). Lets the A → B
/// registration race be forced deterministically: a guard that
/// cleared the slot unconditionally at iteration end would erase
/// B's handle exactly here.
#[cfg(test)]
pub(super) fn set_post_send_hook_for_test(hook: Option<RecvGateHook>) {
    let mut guard = POST_SEND_HOOK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = hook;
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

pub(super) fn run_worker(
    provider: Box<dyn GameProvider + Send>,
    rx: mpsc::Receiver<WorkerRequest>,
    worker_state: Arc<Mutex<SlotState>>,
    worker_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    lifecycle: Arc<Mutex<Lifecycle>>,
) {
    #[cfg(test)]
    {
        let hook = RECV_GATE_HOOK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(hook) = hook {
            hook(provider.name());
        }
    }
    while let Ok(req) = rx.recv() {
        // Registration was established by dispatch before publish;
        // this guard only clears it when the request is done.
        let cancel_guard = CancelGuard {
            slot: Arc::clone(&worker_cancel),
            expected: Arc::clone(&req.cancel),
        };
        let started = Instant::now();
        let shutdown_begun = {
            let lifecycle = lifecycle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            lifecycle.shutdown
        };
        let outcome = if shutdown_begun {
            WorkerOutcome::Cancelled
        } else {
            match catch_unwind(AssertUnwindSafe(|| {
                provider.discover_cancellable(&req.cancel)
            })) {
                Ok(games) => WorkerOutcome::Ok(games),
                Err(_) => WorkerOutcome::Panicked,
            }
        };
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let panicked = matches!(outcome, WorkerOutcome::Panicked);
        // Clear THIS request's registration BEFORE the Idle
        // transition and result send, so no successor dispatch
        // (enabled by the caller reacting to our result) can ever
        // race this cleanup. Lock order: the slot mutex is taken
        // and released here, never nested inside lifecycle/state.
        drop(cancel_guard);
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
        #[cfg(test)]
        {
            let hook = POST_SEND_HOOK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            if let Some(hook) = hook {
                hook(provider.name());
            }
        }
        if panicked {
            if let Ok(mut guard) = worker_state.lock() {
                *guard = SlotState::Dead;
            }
            break;
        }
    }
}
