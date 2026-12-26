//! Own-game banner wide hero fallback: validated copy into the hero cache.

use std::path::Path;

pub(crate) fn resolve_local_own_hero(
    dir: &Path,
    stem: &str,
    target: &Path,
    now_ms: u64,
) -> Option<String> {
    let banner = crate::artwork_local::own_banner_for_target(target)?;
    let bytes = crate::artwork_local::read_local_image_bytes(&banner)?;
    let dims = crate::artwork_ladder::validate_wide_bytes(&bytes).ok()?;
    super::save_hero_bytes(dir, stem, "Local", "", &bytes, dims, "", now_ms).ok()
}

pub(super) fn resolve_local_own_banner(
    dir: &Path,
    stem: &str,
    unique_id: &str,
    name: &str,
    now_ms: u64,
) -> Option<String> {
    if let Some(path) = super::cached_hero(dir, stem) {
        return Some(path.to_string_lossy().into_owned());
    }
    let target = crate::artwork_local::launch_target_for_game(unique_id, name)?;
    resolve_local_own_hero(dir, stem, &target, now_ms)
}
