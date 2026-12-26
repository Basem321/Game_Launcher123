//! Single-flight in-flight deduplication for media lookups so the preview
//! panel and card-artwork pipeline share one network resolution per game.

use radial_media::models::MediaResult;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

struct Flight {
    done: Mutex<Option<MediaResult>>,
    cv: Condvar,
}

type FlightMap = HashMap<String, Arc<Flight>>;

fn map() -> &'static Mutex<FlightMap> {
    static MAP: OnceLock<Mutex<FlightMap>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

struct Cleanup {
    key: String,
    flight: Arc<Flight>,
    finished: bool,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        if !self.finished {
            let mut g = map().lock().unwrap_or_else(|p| p.into_inner());
            if g.get(&self.key)
                .is_some_and(|existing| Arc::ptr_eq(existing, &self.flight))
            {
                g.remove(&self.key);
            }
            let mut done = self.flight.done.lock().unwrap_or_else(|p| p.into_inner());
            if done.is_none() {
                *done = Some(MediaResult::default());
            }
            self.flight.cv.notify_all();
        }
    }
}

/// Execute `run` for `key`, coalescing concurrent callers onto the same
/// in-flight resolution. Waiters receive the leader's cloned `MediaResult`.
pub(crate) fn coalesce<F>(key: &str, run: F) -> MediaResult
where
    F: FnOnce() -> MediaResult,
{
    let norm = key.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return run();
    }
    let (flight, is_leader) = {
        let mut g = map().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(existing) = g.get(&norm) {
            (existing.clone(), false)
        } else {
            let created = Arc::new(Flight {
                done: Mutex::new(None),
                cv: Condvar::new(),
            });
            g.insert(norm.clone(), created.clone());
            (created, true)
        }
    };
    if !is_leader {
        let mut done = flight.done.lock().unwrap_or_else(|p| p.into_inner());
        while done.is_none() {
            done = flight.cv.wait(done).unwrap_or_else(|p| p.into_inner());
        }
        return done.clone().unwrap_or_default();
    }
    let mut cleanup = Cleanup {
        key: norm.clone(),
        flight: flight.clone(),
        finished: false,
    };
    let result = run();
    {
        let mut g = map().lock().unwrap_or_else(|p| p.into_inner());
        if g.get(&norm)
            .is_some_and(|existing| Arc::ptr_eq(existing, &flight))
        {
            g.remove(&norm);
        }
    }
    {
        let mut done = flight.done.lock().unwrap_or_else(|p| p.into_inner());
        *done = Some(result.clone());
        flight.cv.notify_all();
    }
    cleanup.finished = true;
    result
}

/// If `unique_id` belongs to a library entry whose name is an abbreviation
/// (or matches a number-word folder form like "Seven" vs "7"), return the
/// cleaned folder title for strict full-title matching.
pub(crate) fn derived_title_for(
    root: &std::path::Path,
    unique_id: &str,
    name: &str,
) -> Option<String> {
    let games = radial_discovery::scan_service::load_library_cache(&root.join("library.json"));
    let g = games
        .iter()
        .find(|g| g.unique_id.eq_ignore_ascii_case(unique_id))
        .or_else(|| games.iter().find(|g| g.name.eq_ignore_ascii_case(name)))?;
    radial_core::naming::derive_title_from_folder(name, &g.install_dir, &g.exe_path, None)
}

#[cfg(test)]
mod tests {
    use super::coalesce;
    use radial_media::models::MediaResult;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn concurrent_preview_and_card_calls_share_one_resolution() {
        let calls = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let c = calls.clone();
            handles.push(thread::spawn(move || {
                coalesce("test_single_flight_key", || {
                    c.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(80));
                    MediaResult {
                        title: "Shared".to_owned(),
                        ..Default::default()
                    }
                })
            }));
        }
        for h in handles {
            assert_eq!(h.join().unwrap().title, "Shared");
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
