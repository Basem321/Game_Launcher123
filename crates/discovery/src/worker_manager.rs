//! Persistent bounded discovery worker manager with panic recovery.
//!
//! At most ONE worker thread executes a provider at any moment.
//! Workers are reused between scans; a request is dispatched only
//! while the provider's worker is idle — busy work is rejected,
//! never queued behind or duplicated.
//!
//! Slot lifecycle (`Idle`/`Busy`/`Retiring`/`Dead`): a panicked
//! execution (caught via `catch_unwind`) goes Busy -> Retiring
//! (result delivering, dispatch still `Busy`) -> Dead + thread
//! exit; only then may the next dispatch spawn exactly one
//! replacement under the workers lock. A worker stuck in an
//! uninterruptible OS call stays `Busy` (bounded to that one
//! worker, never replaced early; Rust cannot safely kill threads).
//! Healthy providers are unaffected by another provider's panic.
//!
//! Shutdown linearization: dispatch (check + claim + cancel
//! registration + mailbox publish) and `shutdown()` (flip +
//! signal all registered cancels + drop slots) serialize on the
//! `lifecycle` mutex, held only for those short non-blocking
//! steps — never during provider execution. The flip is the
//! linearization point: requests published before it are
//! registered and get cancelled; the worker re-checks eligibility
//! under the same lock before executing, so a queued request that
//! has not started never starts after shutdown; dispatches after
//! the flip return `Shutdown` and spawn nothing. `shutdown()`
//! never joins workers, so a stuck OS call cannot block it.

use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[path = "worker_thread.rs"]
mod worker_thread;

use worker_thread::lock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotState {
    Idle,
    Busy,
    Retiring,
    Dead,
}

struct WorkerRequest {
    generation: u64,
    cancel: Arc<AtomicBool>,
    result_tx: mpsc::Sender<ProviderResult>,
}

/// Outcome of one provider execution on a worker thread.
pub enum WorkerOutcome {
    Ok(Vec<DetectedGame>),
    /// The provider panicked; the worker has been retired.
    Panicked,
    /// Shutdown began before this request started; the provider
    /// was never invoked.
    Cancelled,
}

/// Accepting-vs-shutdown state. Guarded by the manager's
/// `lifecycle` mutex — the linearization point for shutdown.
pub(super) struct Lifecycle {
    shutdown: bool,
}

pub struct ProviderResult {
    pub generation: u64,
    pub elapsed_ms: u64,
    pub outcome: WorkerOutcome,
}

#[derive(Clone)]
struct WorkerSlot {
    tx: mpsc::SyncSender<WorkerRequest>,
    state: Arc<Mutex<SlotState>>,
    active_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// A dispatched request whose result can be collected (or whose
/// deadline/cancellation the caller owns).
pub struct StartedRequest {
    pub generation: u64,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    pub rx: mpsc::Receiver<ProviderResult>,
}

/// Outcome of asking the manager to run a provider.
pub enum Dispatch {
    Started(StartedRequest),
    /// The provider's single worker is still running (or retiring
    /// after a panic). No new thread was created.
    Busy,
    /// The manager is shut down and accepts no new work.
    Shutdown,
}

pub struct DiscoveryWorkerManager {
    workers: Mutex<HashMap<String, WorkerSlot>>,
    lifecycle: Arc<Mutex<Lifecycle>>,
    shutdown: AtomicBool,
    spawned: AtomicUsize,
    generation: AtomicU64,
}

impl Default for DiscoveryWorkerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscoveryWorkerManager {
    pub fn new() -> Self {
        Self {
            workers: Mutex::new(HashMap::new()),
            lifecycle: Arc::new(Mutex::new(Lifecycle { shutdown: false })),
            shutdown: AtomicBool::new(false),
            spawned: AtomicUsize::new(0),
            generation: AtomicU64::new(0),
        }
    }

    /// Total worker threads ever spawned by this manager. Bounded
    /// by the number of distinct provider names (plus one
    /// replacement per crashed worker), never by scan count.
    pub fn spawned_count(&self) -> usize {
        self.spawned.load(Ordering::Relaxed)
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }

    /// Stop accepting work, signal every registered request to
    /// cancel, and drop all mailboxes so idle workers exit. The
    /// lifecycle flip under the mutex is the linearization point:
    /// every request dispatch published before it has its cancel
    /// handle registered in its slot and is signalled here (same
    /// critical section), and no dispatch can publish after it.
    /// Workers stuck in uninterruptible calls are NOT joined;
    /// they exit once the call returns. Idempotent. Never blocks
    /// waiting for a stuck worker.
    pub fn shutdown(&self) {
        let mut lifecycle = lock(&self.lifecycle);
        if lifecycle.shutdown {
            return;
        }
        lifecycle.shutdown = true;
        self.shutdown.store(true, Ordering::Relaxed);
        let mut workers = lock(&self.workers);
        for slot in workers.values() {
            if let Ok(guard) = slot.active_cancel.lock() {
                if let Some(flag) = guard.as_ref() {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            if let Ok(mut state) = slot.state.lock() {
                *state = SlotState::Dead;
            }
        }
        workers.clear();
    }

    /// Spawn the single worker for `name`. Caller holds the workers
    /// lock and has already evicted any dead slot, so at most one
    /// replacement is ever created per crashed worker.
    fn spawn_locked(
        &self,
        name: String,
        provider: Box<dyn GameProvider + Send>,
        workers: &mut HashMap<String, WorkerSlot>,
    ) -> WorkerSlot {
        let (tx, rx) = mpsc::sync_channel::<WorkerRequest>(1);
        let state = Arc::new(Mutex::new(SlotState::Idle));
        let active_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>> = Arc::new(Mutex::new(None));
        let worker_state = Arc::clone(&state);
        let worker_cancel = Arc::clone(&active_cancel);
        let worker_lifecycle = Arc::clone(&self.lifecycle);
        self.spawned.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            worker_thread::run_worker(provider, rx, worker_state, worker_cancel, worker_lifecycle);
        });
        let slot = WorkerSlot {
            tx,
            state,
            active_cancel,
        };
        workers.insert(name, slot.clone());
        slot
    }

    /// Dispatch one provider run to its persistent worker, if
    /// idle. The accept sequence (shutdown check, claim, cancel
    /// registration, publish) runs under the lifecycle mutex
    /// (order: lifecycle -> workers -> slot), so it cannot
    /// interleave with `shutdown()`: every `Started` request has
    /// its cancel registered before shutdown can scan, and none
    /// is accepted after the linearization point. Panicked slots
    /// are replaced here, exactly once.
    pub fn dispatch(&self, provider: Box<dyn GameProvider + Send>) -> Dispatch {
        let name = provider.name().to_owned();
        let _lifecycle = lock(&self.lifecycle);
        if self.is_shutdown() {
            return Dispatch::Shutdown;
        }
        let mut workers = lock(&self.workers);
        let slot = match workers.get(&name) {
            Some(existing) => {
                let dead = matches!(*lock(&existing.state), SlotState::Dead);
                if dead {
                    workers.remove(&name);
                    self.spawn_locked(name.clone(), provider, &mut workers)
                } else {
                    existing.clone()
                }
            }
            None => self.spawn_locked(name.clone(), provider, &mut workers),
        };
        // Claim Idle -> Busy atomically under the state lock. Any
        // other state (Busy/Retiring/Dead raced in) rejects this
        // dispatch without creating a thread.
        {
            let mut state = lock(&slot.state);
            match *state {
                SlotState::Idle => *state = SlotState::Busy,
                _ => return Dispatch::Busy,
            }
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let cancel = Arc::new(AtomicBool::new(false));
        // Register cancellation BEFORE publishing the request:
        // shutdown (serialized by the lifecycle lock) can therefore
        // never miss a queued request's handle.
        if let Ok(mut active) = slot.active_cancel.lock() {
            *active = Some(Arc::clone(&cancel));
        }
        let (result_tx, rx) = mpsc::channel();
        let request = WorkerRequest {
            generation,
            cancel: Arc::clone(&cancel),
            result_tx,
        };
        let unregister = |slot: &WorkerSlot| {
            if let Ok(mut active) = slot.active_cancel.lock() {
                *active = None;
            }
        };
        match slot.tx.try_send(request) {
            Ok(()) => Dispatch::Started(StartedRequest {
                generation,
                cancel,
                started: Instant::now(),
                rx,
            }),
            Err(mpsc::TrySendError::Full(_)) => {
                // Mailbox occupied: a request is already in flight.
                unregister(&slot);
                if let Ok(mut state) = slot.state.lock() {
                    *state = SlotState::Idle;
                }
                Dispatch::Busy
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                // Worker died without reporting (defensive; provider
                // panics are caught in the worker). Mark dead and
                // evict so the NEXT scan spawns one replacement.
                unregister(&slot);
                if let Ok(mut state) = slot.state.lock() {
                    *state = SlotState::Dead;
                }
                workers.retain(|_, existing| !Arc::ptr_eq(&existing.state, &slot.state));
                Dispatch::Busy
            }
        }
    }
}

static GLOBAL_WORKERS: OnceLock<DiscoveryWorkerManager> = OnceLock::new();

/// Process-wide worker manager used by the launcher scan path.
pub fn global_discovery_workers() -> &'static DiscoveryWorkerManager {
    GLOBAL_WORKERS.get_or_init(DiscoveryWorkerManager::new)
}

/// Stop the process-wide manager from accepting new discovery
/// work (application shutdown). Does not block on stuck workers.
pub fn shutdown_discovery_workers() {
    global_discovery_workers().shutdown();
}

#[cfg(test)]
#[path = "worker_shutdown_tests.rs"]
mod shutdown_tests;
