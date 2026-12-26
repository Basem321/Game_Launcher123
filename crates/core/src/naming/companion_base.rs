//! Base-title candidate extraction for Demo/Playtest/Beta and online exact matches.

use super::{is_companion_word_at, strict_title_equal, title_tokens};

/// For `X Demo` / `X Playtest` / `X Beta` (or parenthesized suffix), returns
/// `X` (trimmed of trailing delimiters). Returns `None` for other names.
pub fn demo_base_candidate_title(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let is_tag = |s: &str| matches!(s.trim(), "demo" | "playtest" | "beta");
    let stripped = if trimmed.ends_with(')') {
        let open = trimmed.rfind('(')?;
        let inner = trimmed[open + 1..trimmed.len() - 1]
            .trim()
            .to_ascii_lowercase();
        if is_tag(&inner) {
            Some(trimmed[..open].trim_end())
        } else {
            None
        }
    } else {
        let pos = trimmed.rfind(char::is_whitespace)?;
        let last = trimmed[pos..].trim().to_ascii_lowercase();
        if is_tag(&last) {
            Some(trimmed[..pos].trim_end())
        } else {
            None
        }
    }?;
    let base = stripped
        .trim_end_matches([':', '-', '–', '—', '|'])
        .trim_end();
    (!title_tokens(base).is_empty()).then(|| base.to_owned())
}

fn slice_by_tokens(original: &str, start_tok: usize, end_tok: usize) -> Option<&str> {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut char_start = None;
    for (byte_idx, ch) in original.char_indices() {
        if ch.is_alphanumeric() {
            if char_start.is_none() {
                char_start = Some(byte_idx);
            }
        } else if let Some(s) = char_start.take() {
            spans.push((s, byte_idx));
        }
    }
    if let Some(s) = char_start {
        spans.push((s, original.len()));
    }
    let &(s, _) = spans.get(start_tok)?;
    let &(_, e) = spans.get(end_tok.checked_sub(1)?)?;
    original.get(s..e)
}

fn push_candidate(out: &mut Vec<String>, s: &str) {
    let t = s.trim().trim_matches(|c: char| !c.is_alphanumeric()).trim();
    if !t.is_empty() && !out.iter().any(|e| strict_title_equal(e, t)) {
        out.push(t.to_owned());
    }
}

fn push_segments(out: &mut Vec<String>, slice: &str) {
    push_candidate(out, slice);
    for delim in [" - ", " – ", " — ", ":", "|"] {
        for seg in slice.split(delim) {
            push_candidate(out, seg);
        }
    }
}

/// Candidate base titles for an exact full-title online lookup when no
/// library base matched. Original-cased, most specific candidates first.
pub fn online_base_candidates(name: &str) -> Vec<String> {
    if let Some(demo) = demo_base_candidate_title(name) {
        return vec![demo];
    }
    let tokens = title_tokens(name);
    if !(0..tokens.len()).any(|i| is_companion_word_at(&tokens, i)) {
        return Vec::new();
    }
    let mut comp = vec![false; tokens.len()];
    for i in 0..tokens.len() {
        if is_companion_word_at(&tokens, i) {
            comp[i] = true;
            if tokens[i] == "co" {
                comp[i + 1] = true;
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    let first_comp = comp.iter().position(|c| *c).unwrap_or(tokens.len());
    if first_comp > 0 {
        if let Some(prefix) = slice_by_tokens(name, 0, first_comp) {
            push_segments(&mut out, prefix);
        }
    }
    // Non-companion runs adjacent to a companion token, plus their suffixes
    // after delimiters (so "Yharnam Together: Bloodborne" also yields "Bloodborne").
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if comp[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < tokens.len() && !comp[i] {
            i += 1;
        }
        if (start > 0 && comp[start - 1]) || (i < tokens.len() && comp[i]) {
            runs.push((start, i));
        }
    }
    runs.sort_by_key(|(s, e)| std::cmp::Reverse(e - s));
    for (s, e) in runs {
        if let Some(text) = slice_by_tokens(name, s, e) {
            push_segments(&mut out, text);
        }
    }
    // Prefer shorter full-title segments (e.g. "Bloodborne") for online
    // exact search alongside longer phrases; keep order stable by length asc
    // for multi-segment titles so exact base names are tried early.
    out.truncate(6);
    out
}
