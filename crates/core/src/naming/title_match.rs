//! Full-title acceptance matching with space-insensitive comparison and
//! explicit parenthetical/subtitle/edition rules.
//!
//! Search providers may query reduced windows or joined forms, but remote
//! results MUST be accepted against the game's full effective title — never
//! against a 1-3 word window alone.

use super::NameNormalizer;
use std::collections::HashSet;

const STANDARD_SIMILARITY: f64 = 0.80;
const STRICT_SIMILARITY: f64 = 0.95;

/// Lowercase alphanumeric characters only (spaces and punctuation stripped).
pub fn normalize_compact(name: &str) -> String {
    NameNormalizer::normalize(name)
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

/// Remove balanced `(...)` and `[...]` parenthetical tags (e.g. `(Seamless Co-op)`).
fn strip_parenthetical_tags(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < chars.len() {
        let close = match chars[i] {
            '(' => Some((')', '(')),
            '[' => Some((']', '[')),
            _ => None,
        };
        if let Some((close, open)) = close {
            if let Some(offset) = chars[i + 1..]
                .iter()
                .position(|ch| *ch == close)
                .filter(|offset| !chars[i + 1..i + 1 + offset].contains(&open))
            {
                out.push(' ');
                i += offset + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Return the main title before the first subtitle delimiter (`:`, `|`, ` - `, ` – `).
fn primary_title_before_delimiter(value: &str) -> Option<&str> {
    let mut best: Option<usize> = None;
    for delim in [":", "|", " - ", " – ", " — "] {
        if let Some(idx) = value.find(delim) {
            best = Some(best.map_or(idx, |prev| prev.min(idx)));
        }
    }
    let idx = best?;
    let head = value[..idx].trim();
    (!head.is_empty() && head.len() < value.trim().len()).then_some(head)
}

/// Joined (space-removed) search form for 2-3 word titles (e.g. `"Mouth washing"` -> `"Mouthwashing"`).
pub fn joined_search_form(title: &str) -> Option<String> {
    let base = strip_parenthetical_tags(title);
    let cleaned: String = base
        .replace(['™', '®', '©'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    if !(2..=3).contains(&words.len()) {
        return None;
    }
    if !words
        .iter()
        .all(|w| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric()))
    {
        return None;
    }
    let joined = words.concat();
    (joined.len() >= 4 && joined != cleaned).then_some(joined)
}

fn exact_or_compact(a: &str, b: &str) -> bool {
    let na = NameNormalizer::normalize(a);
    let nb = NameNormalizer::normalize(b);
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na == nb {
        return true;
    }
    let ca: String = na.chars().filter(|c| c.is_alphanumeric()).collect();
    let cb: String = nb.chars().filter(|c| c.is_alphanumeric()).collect();
    !ca.is_empty() && ca == cb
}

fn jaccard_similarity(a: &str, b: &str) -> f64 {
    let na = NameNormalizer::normalize(a);
    let nb = NameNormalizer::normalize(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 1.0;
    }
    let ca: String = na.chars().filter(|c| c.is_alphanumeric()).collect();
    let cb: String = nb.chars().filter(|c| c.is_alphanumeric()).collect();
    if !ca.is_empty() && ca == cb {
        return 1.0;
    }
    let ta: HashSet<&str> = na.split_whitespace().collect();
    let tb: HashSet<&str> = nb.split_whitespace().collect();
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    if union == 0.0 {
        0.0
    } else {
        inter / union
    }
}

/// True when `remote_title` is a valid match for the full `effective_title`.
///
/// Rules:
/// 1. Exact normalized match (handles edition suffixes like GOTY/Remastered).
/// 2. Space-insensitive compact match (`"Mouth washing"` == `"Mouthwashing"`).
/// 3. Parenthetical tag stripping on the effective title (`"Game One (Seamless Co-op)"` == `"Game One"`).
/// 4. Explicit subtitle match (non-strict only): when a title has a delimiter
///    (`:`, `|`, ` - `, ` – `), its primary title matches the other only if that
///    primary title has at least 2 words (never a lone generic word like `"RED"`).
/// 5. Token Jaccard similarity >= 0.80 (standard) or >= 0.95 (strict).
pub fn titles_match_full(effective_title: &str, remote_title: &str, strict: bool) -> bool {
    let eff = effective_title.trim();
    let rem = remote_title.trim();
    if eff.is_empty() || rem.is_empty() {
        return false;
    }
    if exact_or_compact(eff, rem) {
        return true;
    }
    let eff_no_parens = strip_parenthetical_tags(eff);
    if !eff_no_parens.is_empty() && exact_or_compact(&eff_no_parens, rem) {
        return true;
    }
    if !strict {
        if let Some(head) = primary_title_before_delimiter(&eff_no_parens) {
            if head.split_whitespace().count() >= 2 && exact_or_compact(head, rem) {
                return true;
            }
        }
        if let Some(rem_head) = primary_title_before_delimiter(rem) {
            if rem_head.split_whitespace().count() >= 2
                && exact_or_compact(&eff_no_parens, rem_head)
            {
                return true;
            }
        }
    }
    let min = if strict {
        STRICT_SIMILARITY
    } else {
        STANDARD_SIMILARITY
    };
    jaccard_similarity(&eff_no_parens, rem) >= min
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouth_washing_matches_mouthwashing_never_single_words() {
        assert!(titles_match_full("Mouth washing", "Mouthwashing", false));
        assert!(titles_match_full("Mouth washing", "Mouthwashing", true));
        assert!(!titles_match_full("Mouth washing", "Mouth", false));
        assert!(!titles_match_full("Mouth washing", "Mouth", true));
        assert!(!titles_match_full("Mouth washing", "washing", false));
        assert!(!titles_match_full("Mouth washing", "Mouthwashing 2", false));
        assert_eq!(
            joined_search_form("Mouth washing").as_deref(),
            Some("Mouthwashing")
        );
    }

    #[test]
    fn radial_launcher_and_red_prelauncher_never_match_single_words() {
        assert!(!titles_match_full("Radial Launcher", "Radial", false));
        assert!(!titles_match_full("Radial Launcher", "Radial Flow", false));
        assert!(!titles_match_full("RED prelauncher", "RED", false));
        assert!(!titles_match_full(
            "RED prelauncher",
            "Red Dead Redemption",
            false
        ));
    }

    #[test]
    fn editions_parentheticals_and_multiword_subtitles_match_explicitly() {
        assert!(titles_match_full(
            "Borderlands 2: Game of the Year Edition",
            "Borderlands 2",
            false
        ));
        assert!(titles_match_full(
            "Game One (Seamless Co-op)",
            "Game One",
            false
        ));
        assert!(titles_match_full(
            "Game Two: Special Subtitle",
            "Game Two",
            false
        ));
        assert!(!titles_match_full(
            "Game Two: Special Subtitle",
            "Game Two",
            true
        ));
        assert!(!titles_match_full("Red: Something", "Red", false));
    }
}
