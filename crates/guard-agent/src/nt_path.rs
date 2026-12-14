//! Converts NT device paths (`\Device\HarddiskVolumeN\...`) from ETW to Win32 drive paths.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;

/// BUG-046: cached for 60s instead of forever — drives/volumes added
/// after first use appear without restarting the agent. A map miss
/// also forces an immediate refresh.
static DOS_MAP: OnceLock<Mutex<(Instant, HashMap<String, String>)>> = OnceLock::new();
const DOS_MAP_TTL: Duration = Duration::from_secs(60);

fn dos_map() -> HashMap<String, String> {
    let cell = DOS_MAP.get_or_init(|| Mutex::new((Instant::now(), query_dos_device_map())));
    let mut guard = cell.lock().unwrap_or_else(|p| p.into_inner());
    if guard.0.elapsed() >= DOS_MAP_TTL {
        guard.1 = query_dos_device_map();
        guard.0 = Instant::now();
    }
    guard.1.clone()
}

/// Converts an NT device path (if any) to a Win32 path using cached `QueryDosDeviceW` mappings.
pub fn nt_path_to_win32(path: &str) -> String {
    let map = dos_map();
    let converted = nt_path_to_win32_with_map(path, &map);
    if converted == path && path.trim_start().starts_with('\\') {
        // Possible new volume: refresh once and retry before giving up.
        let cell = DOS_MAP.get_or_init(|| Mutex::new((Instant::now(), query_dos_device_map())));
        if let Ok(mut guard) = cell.lock() {
            guard.1 = query_dos_device_map();
            guard.0 = Instant::now();
            return nt_path_to_win32_with_map(path, &guard.1);
        }
    }
    converted
}

pub fn nt_path_to_win32_with_map(path: &str, device_to_drive: &HashMap<String, String>) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let normalized = trimmed.replace('/', "\\");
    let lower = normalized.to_ascii_lowercase();
    for (device_prefix, drive) in device_to_drive {
        let prefix_lower = device_prefix.to_ascii_lowercase();
        if lower == prefix_lower {
            return format!("{drive}\\");
        }
        if lower.starts_with(&format!("{prefix_lower}\\")) {
            let rest = &normalized[device_prefix.len()..];
            return format!("{drive}{rest}");
        }
    }
    trimmed.to_owned()
}

fn query_dos_device_map() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut buf = vec![0u16; 1024];
    for letter in b'A'..=b'Z' {
        let drive = format!("{}:", letter as char);
        let wide: Vec<u16> = drive.encode_utf16().chain(Some(0)).collect();
        let len = unsafe { QueryDosDeviceW(PCWSTR(wide.as_ptr()), Some(&mut buf)) };
        if len > 0 {
            let raw = String::from_utf16_lossy(&buf[..len as usize]);
            // BUG-046: register every target (multi-target drives were
            // collapsed to the first); the first drive letter wins for
            // a device, matching QueryDosDevice's own preference.
            for target in raw.split('\0').filter(|s| !s.is_empty()) {
                map.entry(target.to_owned())
                    .or_insert_with(|| drive.clone());
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::nt_path_to_win32_with_map;
    use std::collections::HashMap;

    #[test]
    fn converts_nt_harddisk_volume_paths_to_win32_drive_paths() {
        let map = HashMap::from([
            (r"\Device\HarddiskVolume3".to_string(), "C:".to_string()),
            (r"\Device\HarddiskVolume5".to_string(), "D:".to_string()),
        ]);
        assert_eq!(
            nt_path_to_win32_with_map(r"\Device\HarddiskVolume5\Games\Example\game.exe", &map),
            r"D:\Games\Example\game.exe"
        );
        assert_eq!(
            nt_path_to_win32_with_map(r"\device\harddiskvolume3\Program Files\App\app.exe", &map),
            r"C:\Program Files\App\app.exe"
        );
        assert_eq!(
            nt_path_to_win32_with_map(r"C:\Games\Example\game.exe", &map),
            r"C:\Games\Example\game.exe"
        );
    }
}
