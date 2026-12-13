//! Persistent bounded discovery worker manager with panic recovery.
//!
//! At most ONE worker thread executes a provider at any moment for
//! the lifetime of the manager. Workers are reused between scans;
//! a request is dispatched only while the provider's worker is
//! idle — a busy worker is never duplicated, and work is never
//! queued behind it (dispatch itself is rejected while busy).
//!
//! Lifecycle (per slot, guarded by `state`):
//! - `Idle`: worker blocked on its mailbox, ready for one request.
//! - `Busy`: claimed by dispatch, executing (possibly stuck in an
//!   uninterruptible OS call, which stays bounded to this worker).
//! - `Retiring`: the provider panicked; execution has unwound and
//!   the result is being delivered, but the worker thread has not
//!   exited yet. Dispatch reports `Busy` — no replacement yet.
//! - `Dead`: the panicked worker has marked itself dead and is
//!   exiting. Only now may the next dispatch retire the slot and
//!   spawn exactly one replacement (serialized by the workers map
//!   lock, so concurrent rescans cannot spawn duplicates).
//!
//! Provider execution runs under `catch_unwind`. A panic never
//! leaves the slot busy: the outcome is reported to the caller as
//! `WorkerOutcome::Panicked`, the slot transitions
//! Busy -> Retiring -> Dead, and the worker thread exits (its
//! provider object is dropped, never reused in a possibly
//! inconsistent state). The next scan spawns one fresh worker.
//! Healthy providers are unaffected by another provider's panic.
//!
//! A worker stuck in an uninterruptible OS call stays `Busy`:
//! scans report it busy, preserve its cached games, and move on.
//! Rust cannot safely kill a thread, so no replacement is ever
//! spawned for a busy provider; the total worker count is bounded
//! by the provider count plus one replacement per crashed worker,
//! never by the number of rescans.

use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[path = "worker_thread.rs"]
mod worker_thread;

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

/// Clears the active-cancellation registration on drop, including
/// abnormal exits, so shutdown never signals a finished request.
struct CancelGuard {
    slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

impl Drop for CancelGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.slot.lock() {
            *guard = None;
        }
    }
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
    shutdown: AtomicBool,
    spawned: AtomicUsize,
    generation: AtomicU64,
}

impl Default for DiscoveryWorkerManager {
    fn default() -> Self {
        Self::new()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

impl DiscoveryWorkerManager {
    pub fn new() -> Self {
        Self {
            workers: Mutex::new(HashMap::new()),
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

    /// Stop accepting work, signal every active request to cancel,
    /// and drop all mailboxes so idle workers exit. Workers stuck
    /// in uninterruptible calls are NOT joined (they cannot be
    /// safely killed); they exit on their own once the call
    /// returns and their result send finds no receiver. Never
    /// blocks waiting for a stuck worker.
    pub fn shutdown(&self) {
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
        self.spawned.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            worker_thread::run_worker(provider, rx, worker_state, worker_cancel);
        });
        let slot = WorkerSlot {
            tx,
            state,
            active_cancel,
        };
        workers.insert(name, slot.clone());
        slot
    }

    /// Dispatch one provider run to its persistent worker, if idle.
    /// A slot whose worker died after a panic is retired and
    /// replaced here — under the workers lock, so concurrent
    /// dispatches create exactly one replacement.
    pub fn dispatch(&self, provider: Box<dyn GameProvider + Send>) -> Dispatch {
        if self.is_shutdown() {
            return Dispatch::Shutdown;
        }
        let name = provider.name().to_owned();
        let mut workers = lock(&self.workers);
        if self.is_shutdown() {
            return Dispatch::Shutdown;
        }
        let slot = match workers.get(&name) {
            Some(existing) => {
                let dead = matches!(*lock(&existing.state), SlotState::Dead) && !self.is_shutdown();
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
        let (result_tx, rx) = mpsc::channel();
        let request = WorkerRequest {
            generation,
            cancel: Arc::clone(&cancel),
            result_tx,
        };
        match slot.tx.try_send(request) {
            Ok(()) => Dispatch::Started(StartedRequest {
                generation,
                cancel,
                started: Instant::now(),
                rx,
            }),
            Err(mpsc::TrySendError::Full(_)) => {
                // Mailbox occupied means a request is already in
                // flight for this slot: treat as busy, claim undone.
                if let Ok(mut state) = slot.state.lock() {
                    *state = SlotState::Idle;
                }
                Dispatch::Busy
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                // Worker died without reporting (defensive; provider
                // panics are caught above). Mark dead and evict so
                // the NEXT scan spawns exactly one replacement.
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
