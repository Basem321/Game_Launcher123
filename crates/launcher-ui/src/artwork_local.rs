//! Local (non-Steam, keyless, offline) artwork discovery:
//! Xbox `MicrosoftGame.Config` splash/logo assets and `.url` shortcut icons.
//! Every resolved path must stay inside the game's own directory and have a
//! raster image extension; traversal and absolute paths are rejected.

use std::path::{Path, PathBuf};

#[path = "artwork_local_scan.rs"]
mod scan;
pub(crate) use scan::{
    cache_wide_local_image, launch_target_for_game, own_banner_for_game, own_banner_for_target,
    read_local_image_bytes,
};

const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "ico"];

fn image_ext_ok(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .is_some_and(|ext| IMAGE_EXTS.contains(&ext.as_str()))
}

/// Extracts an XML-style attribute value (`Name="value"` or `Name='value'`).
pub(crate) fn xml_attr(xml: &str, name: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let needle = format!("{}=", name.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(offset) = lower[search_from..].find(&needle) {
        let name_start = search_from + offset;
        // Must be preceded by whitespace or '<' so `XSplash=` does not match `Splash=`.
        let boundary = name_start == 0
            || lower[..name_start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace() || c == '<');
        let value_start = name_start + needle.len();
        if boundary {
            let rest = xml[value_start..].trim_start();
            let quote = rest.chars().next()?;
            if quote == '"' || quote == '\'' {
                let body = &rest[1..];
                let end = body.find(quote)?;
                let value = body[..end].trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
        search_from = value_start;
    }
    None
}

/// Ordered asset paths declared by `MicrosoftGame.Config`: splash first,
/// then logos (wide/box art is preferred over the tiny square logo).
pub(crate) fn microsoft_game_config_assets(xml: &str) -> Vec<String> {
    [
        "SplashScreenImage",
        "WideTileImage",
        "Square150x150Logo",
        "Square44x44Logo",
        "StoreLogo",
    ]
    .iter()
    .filter_map(|attr| xml_attr(xml, attr))
    .collect()
}

/// Parses `IconFile=` from a Windows `.url` internet shortcut.
pub(crate) fn parse_url_icon(content: &str) -> Option<String> {
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("IconFile") {
            let value = value.trim().trim_matches('"').trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn resolve_under(root: &Path, relative: &str) -> Option<PathBuf> {
    let normalized = relative.trim().replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.starts_with("//")
        || normalized.contains(':')
        || normalized.split('/').any(|part| part == "..")
    {
        return None;
    }
    let candidate = root.join(&normalized);
    if !candidate.is_file() || !image_ext_ok(&candidate) {
        return None;
    }
    let root_canon = root.canonicalize().ok()?;
    let canon = candidate.canonicalize().ok()?;
    canon.starts_with(&root_canon).then_some(canon)
}

fn read_text_capped(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > max_bytes {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Existing local artwork candidates for a launch target (exe, `.url`, or
/// game folder), in priority order. Read-only and offline.
pub(crate) fn local_art_candidates(target: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let base = if target.is_file() {
        target.parent().map(Path::to_path_buf)
    } else {
        Some(target.to_path_buf())
    };
    let Some(base) = base else {
        return found;
    };
    let mut push = |path: PathBuf| {
        if !found.iter().any(|existing| existing == &path) {
            found.push(path);
        }
    };

    // Own-game directory banner first, ahead of config assets and `.url` icons.
    for banner in scan::own_banner_candidates(&base) {
        push(banner);
    }

    for config_rel in ["MicrosoftGame.Config", "Content/MicrosoftGame.Config"] {
        let config_path = base.join(config_rel);
        let Some(xml) = read_text_capped(&config_path, 512 * 1024) else {
            continue;
        };
        let Some(config_dir) = config_path.parent() else {
            continue;
        };
        for asset in microsoft_game_config_assets(&xml) {
            if let Some(path) = resolve_under(config_dir, &asset) {
                push(path);
            }
        }
    }

    let url_files: Vec<PathBuf> = if target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("url"))
    {
        vec![target.to_path_buf()]
    } else {
        let stem = target
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let mut candidates = vec![base.join(format!("{stem}.url"))];
        candidates.push(base.join("Game.url"));
        candidates
    };
    for url_file in url_files {
        let Some(content) = read_text_capped(&url_file, 64 * 1024) else {
            continue;
        };
        let Some(icon) = parse_url_icon(&content) else {
            continue;
        };
        if let Some(path) = resolve_under(&base, &icon) {
            push(path);
        }
    }
    found
}

/// Returns a validated wide local artwork copy under the asset-scope
/// `artwork/local-art/` directory for a launch target.
#[tauri::command]
pub async fn get_local_source_art(path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = PathBuf::from(path.trim());
        if path.trim().is_empty() || !target.exists() {
            return None;
        }
        let dest = crate::artwork_commands::artwork_dir().join("local-art");
        local_art_candidates(&target)
            .into_iter()
            .find_map(|source| cache_wide_local_image(&source, &dest))
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|error| format!("local source artwork task failed: {error}"))
}

#[cfg(test)]
#[path = "artwork_local_tests.rs"]
mod tests;
