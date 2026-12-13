//! Persistent bounded discovery worker manager.
//!
//! At most ONE worker thread exists per provider name for the
//! lifetime of the manager, however many scans run. Workers are
//! reused between scans; a request is dispatched only while the
//! provider's worker is idle — a busy worker is never duplicated,
//! and work is never queued behind it (the mailbox holds at most
//! the single in-flight request by construction, and dispatch
//! itself is rejected while busy).
//!
//! A worker stuck in an uninterruptible OS call stays marked
//! busy: scans report it failed/busy, preserve its cached games,
//! and move on. It recovers automatically when the stuck call
//! eventually returns. Rust cannot safely kill a thread, so no
//! replacement thread is ever spawned for a busy provider; the
//! total worker count is bounded by the provider count, never by
//! the number of rescans.

use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

struct WorkerRequest {
    generation: u64,
    cancel: Arc<AtomicBool>,
    result_tx: mpsc::Sender<(u64, u64, Vec<DetectedGame>)>,
}

#[derive(Clone)]
struct WorkerSlot {
    tx: mpsc::SyncSender<WorkerRequest>,
    busy: Arc<AtomicBool>,
    active_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

/// A dispatched request whose result can be collected (or whose
/// deadline/cancellation the caller owns).
pub struct StartedRequest {
    pub generation: u64,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
    pub rx: mpsc::Receiver<(u64, u64, Vec<DetectedGame>)>,
}

/// Outcome of asking the manager to run a provider.
pub enum Dispatch {
    Started(StartedRequest),
    /// The provider's single worker is still running a previous
    /// request (possibly stuck). No new thread was created.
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
    /// returns and their result send finds no receiver.
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        for slot in workers.values() {
            if let Ok(mut guard) = slot.active_cancel.lock() {
                if let Some(flag) = guard.as_ref() {
                    flag.store(true, Ordering::Relaxed);
                }
            }
        }
        workers.clear();
    }

    fn slot_for(&self, provider: Box<dyn GameProvider + Send>) -> WorkerSlot {
        let name = provider.name().to_owned();
        let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(slot) = workers.get(&name) {
            return slot.clone();
        }
        let (tx, rx) = mpsc::sync_channel::<WorkerRequest>(1);
        let busy = Arc::new(AtomicBool::new(false));
        let active_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>> = Arc::new(Mutex::new(None));
        let worker_busy = Arc::clone(&busy);
        let worker_cancel = Arc::clone(&active_cancel);
        self.spawned.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            while let Ok(req) = rx.recv() {
                if let Ok(mut guard) = worker_cancel.lock() {
                    *guard = Some(Arc::clone(&req.cancel));
                }
                let started = Instant::now();
                let games = provider.discover_cancellable(&req.cancel);
                let elapsed = started.elapsed().as_millis() as u64;
                if let Ok(mut guard) = worker_cancel.lock() {
                    *guard = None;
                }
                worker_busy.store(false, Ordering::Relaxed);
                let _ = req.result_tx.send((req.generation, elapsed, games));
            }
        });
        let slot = WorkerSlot {
            tx,
            busy,
            active_cancel,
        };
        workers.insert(name, slot.clone());
        slot
    }

    /// Dispatch one provider run to its persistent worker, if idle.
    pub fn dispatch(&self, provider: Box<dyn GameProvider + Send>) -> Dispatch {
        if self.is_shutdown() {
            return Dispatch::Shutdown;
        }
        let slot = self.slot_for(provider);
        if slot.busy.swap(true, Ordering::Relaxed) {
            return Dispatch::Busy;
        }
        if self.is_shutdown() {
            slot.busy.store(false, Ordering::Relaxed);
            return Dispatch::Shutdown;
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
                slot.busy.store(false, Ordering::Relaxed);
                Dispatch::Busy
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                // Worker died (panic in provider code): evict the
                // slot so the NEXT scan spawns exactly one
                // replacement. This scan preserves cached games.
                slot.busy.store(false, Ordering::Relaxed);
                let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
                workers.retain(|_, existing| !Arc::ptr_eq(&existing.busy, &slot.busy));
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
