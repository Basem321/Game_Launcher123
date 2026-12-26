//! Generic short-name title derivation, placeholder detection, and non-game
//! launcher/application filtering. Pure (zero Windows APIs, no per-game rules).

use super::cleaner::NameCleaner;
use super::companion::title_tokens;
#[path = "title_derive_tables.rs"]
mod tables;
use super::title_sanity::TitleSanity;
use tables::{
    dir_segments, is_version_like, strip_brackets, tokens_with_digits, RELEASE_TAG_PHRASES,
    RELEASE_TAG_WORDS,
};

/// Clean release/repack/version tags from a folder or release name while
/// preserving legitimate title words (`Collection`, `Special Edition`, `HD`).
pub fn clean_release_title(raw: &str) -> String {
    let truncated: String = raw.trim().chars().take(256).collect();
    let no_brackets = strip_brackets(&truncated);
    let mut tokens: Vec<String> = Vec::new();
    let mut in_version = false;
    for seg in
        no_brackets.split(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | '—' | '/' | '\\'))
    {
        let trimmed =
            seg.trim_matches(|c: char| matches!(c, '.' | ':' | ';' | ',' | '|' | '+' | '~'));
        if trimmed.is_empty() {
            continue;
        }
        if is_version_like(trimmed) {
            in_version = true;
            continue;
        }
        for part in trimmed.split('.') {
            if part.is_empty() {
                continue;
            }
            if is_version_like(part) {
                in_version = true;
                continue;
            }
            if in_version && part.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            in_version = false;
            tokens.push(part.to_owned());
        }
    }
    let lower_toks: Vec<String> = tokens.iter().map(|t| t.to_ascii_lowercase()).collect();
    let mut kept: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let mut matched_len = 0usize;
        for phrase in RELEASE_TAG_PHRASES {
            if i + phrase.len() <= lower_toks.len()
                && lower_toks[i..i + phrase.len()]
                    .iter()
                    .map(String::as_str)
                    .eq(phrase.iter().copied())
            {
                matched_len = phrase.len();
                break;
            }
        }
        if matched_len > 0 {
            i += matched_len;
            continue;
        }
        let low = lower_toks[i].as_str();
        if RELEASE_TAG_WORDS.contains(&low)
            || (low.starts_with("multi")
                && low[5..].bytes().all(|b| b.is_ascii_digit())
                && low.len() <= 7)
        {
            i += 1;
            continue;
        }
        if matches!(low, "build" | "update" | "patch" | "version")
            && lower_toks
                .get(i + 1)
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        {
            i += 2;
            continue;
        }
        kept.push(tokens[i].clone());
        i += 1;
    }
    kept.join(" ").trim().to_owned()
}

fn is_acronym_of(short: &str, long_tokens: &[String]) -> bool {
    let letters: Vec<char> = short
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if letters.len() < 2 || letters.len() > 8 || long_tokens.len() < letters.len() {
        return false;
    }
    let initials: Vec<char> = long_tokens
        .iter()
        .filter_map(|t| t.chars().next())
        .collect();
    (0..=initials.len() - letters.len())
        .any(|start| initials[start..start + letters.len()] == letters[..])
}

/// True when `short` appears to be an abbreviation or truncated prefix of `full`.
pub fn is_abbreviation_of(short: &str, full: &str) -> bool {
    let s_toks = tokens_with_digits(short);
    let f_toks = tokens_with_digits(full);
    if s_toks.is_empty() || f_toks.is_empty() {
        return false;
    }
    if s_toks == f_toks && title_tokens(short) != title_tokens(full) {
        return true;
    }
    if f_toks.len() <= s_toks.len() && full.len() <= short.len() + 2 {
        return false;
    }
    if s_toks.len() == 1 {
        let s = &s_toks[0];
        return (s == &f_toks[0] && f_toks.len() >= 2) || is_acronym_of(s, &f_toks);
    }
    let mut fi = 0usize;
    let mut expanded = false;
    for st in &s_toks {
        if let Some(pos) = f_toks[fi..].iter().position(|ft| ft == st) {
            fi += pos + 1;
            continue;
        }
        let letters: Vec<char> = st.chars().collect();
        let mut matched_span = false;
        if letters.len() >= 2 && fi + letters.len() <= f_toks.len() {
            let search_from = fi;
            for start in search_from..=(f_toks.len() - letters.len()) {
                let initials: Vec<char> = f_toks[start..start + letters.len()]
                    .iter()
                    .filter_map(|t| t.chars().next())
                    .collect();
                if initials == letters {
                    fi = start + letters.len();
                    expanded = true;
                    matched_span = true;
                    break;
                }
            }
        }
        if !matched_span {
            return false;
        }
    }
    expanded || f_toks.len() > s_toks.len()
}

/// Derive a clean full title from install folder segments or exe `ProductName`
/// when `name` is an abbreviation / short executable name.
pub fn derive_title_from_folder(
    name: &str,
    install_dir: &str,
    exe_path: &str,
    product_name: Option<&str>,
) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut candidates = Vec::new();
    for seg in dir_segments(install_dir, exe_path) {
        let cleaned = clean_release_title(&seg);
        if TitleSanity::is_sane_name(Some(&cleaned)) && !NameCleaner::is_generic_exe_name(&cleaned)
        {
            candidates.push(cleaned);
        }
    }
    if let Some(prod) = product_name {
        let cleaned = clean_release_title(prod);
        if TitleSanity::is_sane_name(Some(&cleaned)) && !NameCleaner::is_generic_exe_name(&cleaned)
        {
            candidates.push(cleaned);
        }
    }
    candidates
        .into_iter()
        .find(|cand| is_abbreviation_of(trimmed, cand))
}

/// True for placeholder Steam names such as `appid_17520`.
pub fn is_placeholder_appid_title(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower
        .strip_prefix("appid_")
        .or_else(|| lower.strip_prefix("appid "))
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// Exclude known non-game launchers / creative apps that falsely pass game
/// evidence heuristics (e.g. shipping `EOSSDK` or `nvngx_dlss.dll`).
/// Does NOT exclude `TLauncher`, `Minecraft Launcher`, or `Show in Folder`.
pub fn is_excluded_non_game_app(name: &str, exe_path: &str, install_dir: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let exe_file = exe_path
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let dir = install_dir.trim().to_ascii_lowercase();
    if exe_file == "epicgameslauncher.exe" || n == "epic games launcher" {
        return true;
    }
    if matches!(exe_file.as_str(), "ealauncher.exe" | "eadesktop.exe") {
        return true;
    }
    if (n == "ea" || n == "ea app")
        && (dir.contains("ea desktop") || dir.contains("electronic arts"))
    {
        return true;
    }
    n == "davinci resolve"
        || (exe_file == "resolve.exe" && (dir.contains("davinci") || n.contains("davinci")))
}

#[cfg(test)]
#[path = "title_derive_tests.rs"]
mod tests;
