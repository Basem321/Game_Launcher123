//! Generic companion launcher / mod detection and strict base-title matching.
//!
//! Pure logic only (no Windows APIs, no network). A candidate is a companion
//! only when:
//! - it does not carry its own store AppID ("store entry with own AppID/art
//!   stays a normal game"); AND
//! - its name contains another game's FULL title as a contiguous token span
//!   PLUS a companion word (launcher, co-op/coop, seamless, mod, trainer)
//!   OUTSIDE that span; OR its executable/launch target sits inside another
//!   game's specific install folder and is not that game's main executable.
//!
//! Demo / Playtest / Beta art inheritance is separate from companion status
//! and uses `demo_base_candidate_title` + `strict_title_equal`.

/// Minimal game identity used by companion classification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompanionEntry {
    pub unique_id: String,
    pub name: String,
    pub steam_app_id: String,
    pub install_dir: String,
    pub exe_path: String,
    pub launch_target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCompanionMatch {
    pub base_unique_id: String,
    pub base_name: String,
    pub base_steam_app_id: String,
    pub reason: &'static str,
}

/// Lowercase alphanumeric word tokens (`co-op` -> `co`, `op`). Keeps all words
/// (edition/remaster words are never stripped, unlike loose normalizers).
pub fn title_tokens(value: &str) -> Vec<String> {
    value
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Strict full-title equality: identical non-empty token sequence (case and
/// punctuation/spacing insensitive, no fuzzy similarity, no prefix match).
pub fn strict_title_equal(a: &str, b: &str) -> bool {
    let ta = title_tokens(a);
    !ta.is_empty() && ta == title_tokens(b)
}

pub(super) fn is_companion_word_at(tokens: &[String], index: usize) -> bool {
    let word = tokens[index].as_str();
    if matches!(word, "launcher" | "seamless" | "mod" | "trainer" | "coop") {
        return true;
    }
    word == "co" && tokens.get(index + 1).is_some_and(|next| next == "op")
}

/// True when the title contains a standalone companion word/phrase token.
pub fn has_companion_word(title: &str) -> bool {
    let tokens = title_tokens(title);
    (0..tokens.len()).any(|i| is_companion_word_at(&tokens, i))
}

fn span_has_outside_companion(tokens: &[String], start: usize, end: usize) -> bool {
    (0..tokens.len()).any(|i| {
        let outside = i < start || i >= end;
        outside && is_companion_word_at(tokens, i)
    })
}

fn title_contains_companion_word_outside(tokens: &[String]) -> bool {
    (0..tokens.len()).any(|i| is_companion_word_at(tokens, i))
}

/// True when `candidate_name` contains `base_name`'s full token sequence as a
/// contiguous span and a companion word appears OUTSIDE that span. Two titles
/// that are identical are never companion/base pairs.
pub fn title_companion_match(candidate_name: &str, base_name: &str) -> bool {
    let tokens = title_tokens(candidate_name);
    let base = title_tokens(base_name);
    if base.is_empty()
        || tokens.len() <= base.len()
        || !title_contains_companion_word_outside(&tokens)
    {
        return false;
    }
    if strict_title_equal(candidate_name, base_name) {
        return false;
    }
    (0..=tokens.len() - base.len()).any(|start| {
        tokens[start..start + base.len()] == base[..]
            && span_has_outside_companion(&tokens, start, start + base.len())
    })
}

#[path = "companion_base.rs"]
mod base_candidates;
#[path = "companion_folder.rs"]
mod folder;
pub use base_candidates::{demo_base_candidate_title, online_base_candidates};

fn clean_norm_path(raw: &str) -> String {
    let p = raw.trim().replace('/', "\\").to_ascii_lowercase();
    let p = p.strip_prefix(r"\\?\").unwrap_or(&p).to_owned();
    p.trim_end_matches('\\').to_owned()
}

fn path_root_for(base: &CompanionEntry) -> String {
    let dir = clean_norm_path(&base.install_dir);
    if !dir.is_empty() {
        return dir;
    }
    let exe = clean_norm_path(&base.exe_path);
    exe.rfind('\\')
        .map(|i| exe[..i].to_owned())
        .unwrap_or_default()
}

fn specific_folder_depth(root: &str) -> usize {
    root.split('\\')
        .filter(|seg| !seg.is_empty() && !seg.ends_with(':'))
        .count()
}

fn path_target_for(entry: &CompanionEntry) -> String {
    let exe = clean_norm_path(&entry.exe_path);
    if !exe.is_empty() {
        exe
    } else {
        clean_norm_path(&entry.launch_target)
    }
}

fn main_exe_for(base: &CompanionEntry) -> String {
    let exe = clean_norm_path(&base.exe_path);
    if !exe.is_empty() {
        exe
    } else {
        clean_norm_path(&base.launch_target)
    }
}

/// Executable / shortcut target sits inside base's install folder and is not
/// base's main executable. Shared folders (`C:\`, `C:\Games`, Downloads,
/// Desktop, profile, Program Files, `steamapps\common`, ...) never count.
/// Same rule with extra shared roots (moved/redirected known folders and
/// launcher library roots) injected by the platform layer.
pub fn target_inside_base_folder_with(
    candidate: &CompanionEntry,
    base: &CompanionEntry,
    shared_roots: &[String],
) -> bool {
    let target = path_target_for(candidate);
    let root = path_root_for(base);
    let main_exe = main_exe_for(base);
    if target.is_empty()
        || root.is_empty()
        || specific_folder_depth(&root) < 2
        || folder::is_shared_base_root(&root, shared_roots)
    {
        return false;
    }
    if !main_exe.is_empty() && target == main_exe {
        return false;
    }
    let base_launch = clean_norm_path(&base.launch_target);
    if !base_launch.is_empty() && target == base_launch && base_launch != main_exe {
        return false;
    }
    target.starts_with(&format!("{root}\\")) && target.len() > root.len() + 1
}

fn own_store_app_id(entry: &CompanionEntry) -> bool {
    let id = entry.steam_app_id.trim();
    !id.is_empty() && id != "480"
}

/// Library companion classification: install-folder containment first, then
/// title full-span + companion word (longest base title wins). Entries with
/// their own non-480 Steam AppID stay normal store games.
pub fn classify_companion_in_library(
    candidate: &CompanionEntry,
    library: &[CompanionEntry],
) -> Option<LibraryCompanionMatch> {
    classify_companion_in_library_with(candidate, library, &[])
}

/// Library companion classification with injected shared roots (known
/// folders, library containers) so shared folders never act as base folders.
pub fn classify_companion_in_library_with(
    candidate: &CompanionEntry,
    library: &[CompanionEntry],
    shared_roots: &[String],
) -> Option<LibraryCompanionMatch> {
    if own_store_app_id(candidate) || candidate.name.trim().is_empty() {
        return None;
    }
    let mut best: Option<(u8, usize, LibraryCompanionMatch)> = None;
    for base in library {
        if base.unique_id.eq_ignore_ascii_case(&candidate.unique_id) {
            continue;
        }
        if base.name.trim().is_empty() || strict_title_equal(&candidate.name, &base.name) {
            continue;
        }
        let (priority, matched) = if target_inside_base_folder_with(candidate, base, shared_roots) {
            (2u8, true)
        } else {
            (1u8, title_companion_match(&candidate.name, &base.name))
        };
        if !matched {
            continue;
        }
        let base_len = title_tokens(&base.name).len();
        let replace = match &best {
            None => true,
            Some((best_prio, best_len, _)) => (priority, base_len) > (*best_prio, *best_len),
        };
        if replace {
            let reason = if priority == 2 {
                "install-folder"
            } else {
                "title"
            };
            best = Some((
                priority,
                base_len,
                LibraryCompanionMatch {
                    base_unique_id: base.unique_id.clone(),
                    base_name: base.name.clone(),
                    base_steam_app_id: base.steam_app_id.clone(),
                    reason,
                },
            ));
        }
    }
    best.map(|(_, _, found)| found)
}

#[cfg(test)]
#[path = "companion_folder_tests.rs"]
mod folder_tests;
#[cfg(test)]
#[path = "companion_tests.rs"]
mod tests;
