//! Shared-folder detection for install-folder companion matching.
//!
//! Pure path logic (no Windows APIs). Moved or redirected known folders are
//! injected by the caller via `shared_roots`; the built-in rules below cover
//! the default names too so the rule holds even without injection.

/// True when a normalized `root` is a shared folder that must never count as
/// one game's own install folder: Desktop, Downloads, Documents, the user
/// profile, Program Files, drive roots, launcher library roots and game
/// container folders (`steamapps`, `steamapps\common`, `Games`).
pub(super) fn is_shared_base_root(root: &str, shared_roots: &[String]) -> bool {
    if root.is_empty() {
        return true;
    }
    let segs: Vec<&str> = root.split('\\').filter(|s| !s.is_empty()).collect();
    if segs.len() <= 1 {
        return true; // drive root (C:/) or bare segment
    }
    if root.starts_with("\\\\") && segs.len() <= 2 {
        return true; // UNC share root (\\server\share)
    }
    if shared_roots
        .iter()
        .any(|s| super::clean_norm_path(s) == root)
    {
        return true;
    }
    let last = segs[segs.len() - 1];
    let parent = segs[segs.len() - 2];
    if matches!(
        last,
        "games"
            | "steamapps"
            | "steamlibrary"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "users"
            | "desktop"
            | "downloads"
            | "documents"
    ) {
        return true;
    }
    if last == "common" && parent == "steamapps" {
        return true;
    }
    parent == "users" && segs.len() >= 3 // C:/Users/<name> profile root
}
