//! Converts NT device paths (`\Device\HarddiskVolumeN\...`) from ETW to Win32 drive paths.

use std::collections::HashMap;
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;

static DOS_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Converts an NT device path (if any) to a Win32 path using cached `QueryDosDeviceW` mappings.
pub fn nt_path_to_win32(path: &str) -> String {
    let map = DOS_MAP.get_or_init(query_dos_device_map);
    nt_path_to_win32_with_map(path, map)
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
            if let Some(target) = raw.split('\0').find(|s| !s.is_empty()) {
                map.insert(target.to_owned(), drive);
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
