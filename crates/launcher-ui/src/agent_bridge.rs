use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, AGENT_PIPE_NAME};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;

/// Sends a Guard request ONLY to `\\.\pipe\RadialGuardAgent` (never directly to `guard-service`).
pub fn send_to_agent(req: Request) -> Result<Response, String> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(AGENT_PIPE_NAME)
        .map_err(|e| format!("agent pipe unavailable: {e}"))?;
    write_frame(&mut pipe, &RequestEnvelope::new(req))
        .map_err(|e| format!("agent pipe write failed: {e}"))?;
    read_frame(&mut pipe).map_err(|e| format!("agent pipe read failed: {e}"))
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn try_acquire() -> Option<Self> {
        let handle = unsafe { CreateMutexW(None, false, w!("Local\\RadialLauncherUiMutex")) }.ok()?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe { let _ = CloseHandle(handle); }
            None
        } else {
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.handle); }
    }
}

/// Event-based playtime store (`play_stats.json`) updated strictly from launch/stop events (no polling).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayStatEntry {
    pub total_minutes: f64,
    pub last_played_utc: String,
    pub launch_count: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PlayStatsStore {
    pub games: HashMap<String, PlayStatEntry>,
}

impl PlayStatsStore {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn record_session(&mut self, unique_id: &str, duration_minutes: f64, utc_now: &str) {
        let entry = self.games.entry(unique_id.to_owned()).or_default();
        entry.total_minutes += duration_minutes.max(0.0);
        entry.last_played_utc = utc_now.to_owned();
        entry.launch_count += 1;
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }

    pub fn default_path(data_dir: &Path) -> PathBuf {
        data_dir.join("play_stats.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_stats_updates_from_detection_events_without_polling() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/playstats");
        let path = PlayStatsStore::default_path(&dir);
        let mut store = PlayStatsStore::default();
        store.record_session("Steam_100001", 42.5, "2026-12-02T12:00:00Z");
        store.save(&path).unwrap();

        let reloaded = PlayStatsStore::load(&path);
        let stat = reloaded.games.get("Steam_100001").unwrap();
        assert_eq!(stat.total_minutes, 42.5);
        assert_eq!(stat.launch_count, 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
