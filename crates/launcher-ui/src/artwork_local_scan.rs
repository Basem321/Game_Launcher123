//! Safe own-directory banner discovery, library launch-target lookup, and
//! asset-scope local image caching for non-Steam games.

use std::path::{Path, PathBuf};

const MAX_LOCAL_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_LOCAL_DIMENSION: u32 = 16_384;

fn base_dir(target: &Path) -> Option<PathBuf> {
    if target.is_file() {
        target.parent().map(Path::to_path_buf)
    } else {
        Some(target.to_path_buf())
    }
}

pub(crate) fn read_local_image_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (width, height) = crate::artwork_dims::image_dimensions(&bytes)?;
    (width > 0 && height > 0 && width <= MAX_LOCAL_DIMENSION && height <= MAX_LOCAL_DIMENSION)
        .then_some(bytes)
}

/// Own-game-directory banner candidates (`launcher/art/home-banner.jpg`,
/// `banner.png`, `hero.jpg`) discovered only inside the game's own root.
pub(crate) fn own_banner_candidates(base: &Path) -> Vec<PathBuf> {
    let Ok(root) = base.canonicalize() else {
        return Vec::new();
    };
    let dirs = [
        base.join("launcher").join("art"),
        base.join("art"),
        base.join("launcher"),
        base.join("assets"),
        base.join("images"),
        base.to_path_buf(),
    ];
    let mut ranked: Vec<(u8, usize, String, PathBuf)> = Vec::new();
    for (dir_index, dir) in dirs.iter().enumerate() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = match path.file_name().and_then(|n| n.to_str()) {
                Some(name) => name.to_ascii_lowercase(),
                None => continue,
            };
            if name.ends_with(".ico") || !super::image_ext_ok(&path) {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let rank = if stem.contains("home-banner") {
                0
            } else if stem.contains("banner") {
                1
            } else if stem == "hero" || stem.contains("hero") {
                2
            } else {
                continue;
            };
            let Ok(canonical) = path.canonicalize() else {
                continue;
            };
            if !canonical.starts_with(&root) || read_local_image_bytes(&canonical).is_none() {
                continue;
            }
            ranked.push((rank, dir_index, name, canonical));
        }
    }
    ranked.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let mut found = Vec::new();
    for (_, _, _, path) in ranked {
        if !found.contains(&path) {
            found.push(path);
        }
    }
    found
}

pub(crate) fn own_banner_for_target(target: &Path) -> Option<PathBuf> {
    let base = base_dir(target)?;
    own_banner_candidates(&base).into_iter().next()
}

pub(crate) fn library_launch_target(raw: &str, unique_id: &str, name: &str) -> Option<PathBuf> {
    let value: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let games = value
        .get("games")
        .and_then(|v| v.as_array())
        .or_else(|| value.as_array())?;
    let uid = unique_id.trim();
    let wanted_name = name.trim();
    let mut by_name = None;
    for game in games {
        let entry_id = game.get("UniqueId").and_then(|v| v.as_str()).unwrap_or("");
        let entry_name = game.get("Name").and_then(|v| v.as_str()).unwrap_or("");
        let pick = |key: &str| {
            game.get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.exists())
        };
        let Some(target) = pick("ExePath").or_else(|| pick("LaunchTarget")) else {
            continue;
        };
        if !uid.is_empty() && entry_id.eq_ignore_ascii_case(uid) {
            return Some(target);
        }
        if !wanted_name.is_empty() && entry_name.eq_ignore_ascii_case(wanted_name) {
            by_name = Some(target);
        }
    }
    by_name
}

pub(crate) fn launch_target_for_game(unique_id: &str, name: &str) -> Option<PathBuf> {
    let path = crate::launcher_settings::data_dir().join("library.json");
    let raw = std::fs::read_to_string(path).ok()?;
    library_launch_target(&raw, unique_id, name)
}

pub(crate) fn own_banner_for_game(unique_id: &str, name: &str) -> Option<PathBuf> {
    launch_target_for_game(unique_id, name).and_then(|target| own_banner_for_target(&target))
}

fn magic_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Wide local image copied under the artwork asset-scope directory.
pub(crate) fn cache_wide_local_image(source: &Path, dest_dir: &Path) -> Option<PathBuf> {
    let canonical = source.canonicalize().ok()?;
    let bytes = read_local_image_bytes(&canonical)?;
    crate::artwork_ladder::validate_wide_bytes(&bytes).ok()?;
    let ext = magic_ext(&bytes)?;
    std::fs::create_dir_all(dest_dir).ok()?;
    let stem = crate::artwork_commands::cache_stem(&canonical.to_string_lossy());
    let dest = dest_dir.join(format!("{stem}.{ext}"));
    if dest.is_file() {
        return Some(dest);
    }
    let tmp = dest_dir.join(format!(".{stem}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, &bytes).ok()?;
    if std::fs::rename(&tmp, &dest).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return dest.is_file().then_some(dest);
    }
    Some(dest)
}
