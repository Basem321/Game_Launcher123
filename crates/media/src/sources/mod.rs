pub(crate) mod endpoints;
pub mod igdb;
pub mod local;
pub mod sgdb;
pub mod steam;
pub mod wikipedia;
pub(crate) mod worker;
pub mod worker_search;

use crate::failure_cache::MediaFailureKind;
use crate::models::MediaResult;
use radial_core::naming::{joined_search_form, titles_match_full, NameCandidate, NameNormalizer};
use std::collections::HashSet;

pub const STANDARD_SIMILARITY: f64 = 0.80;
pub const STRICT_REDUCED_SIMILARITY: f64 = 0.95;

pub fn title_similarity(a: &str, b: &str) -> f64 {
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

/// Acceptance check against the game's full effective title (space-insensitive
/// plus explicit parenthetical/subtitle/edition rules).
pub fn is_title_match(effective_title: &str, remote: &str, strict: bool) -> bool {
    titles_match_full(effective_title, remote, strict)
}

/// Build search queries from the full effective title: full title first,
/// joined (space-removed) form second (so "Mouth washing" queries "Mouthwashing"),
/// then remaining generated candidates. Results MUST still be accepted against
/// the full effective title, never against a reduced query window.
pub fn build_search_queries(
    effective_name: &str,
    candidates: &[NameCandidate],
    limit: usize,
) -> Vec<NameCandidate> {
    let mut out: Vec<NameCandidate> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |name: String, reduced: bool, kind: &str| {
        if out.len() >= limit {
            return;
        }
        let trimmed = name.trim().to_owned();
        if trimmed.len() < 2 {
            return;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(NameCandidate {
                name: trimmed,
                reduced,
                kind: kind.to_owned(),
            });
        }
    };
    let eff = effective_name.trim();
    if !eff.is_empty() {
        push(eff.to_owned(), false, "full");
        if let Some(joined) = joined_search_form(eff) {
            push(joined, false, "joined");
        }
    }
    for candidate in candidates {
        push(candidate.name.clone(), candidate.reduced, &candidate.kind);
    }
    out
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum SourceOutcome {
    Found(MediaResult),
    Skipped {
        reason: String,
    },
    Failed {
        kind: MediaFailureKind,
        reason: String,
    },
}

pub fn classify_http_status(status: u16) -> (MediaFailureKind, String) {
    // BUG-061: 400 is a client/query error, not a key problem — classify
    // it (and other 4xx like 404 handled by callers) as transient
    // Network so a malformed query does not masquerade as a bad key.
    // 401/403 remain InvalidKey; the resolver remaps keyless sources.
    match status {
        401 => (
            MediaFailureKind::InvalidKey,
            String::from("invalid key (401)"),
        ),
        403 => (
            MediaFailureKind::InvalidKey,
            String::from("invalid key (403)"),
        ),
        400 => (MediaFailureKind::Network, String::from("bad request (400)")),
        429 => (
            MediaFailureKind::RateLimited,
            String::from("rate limited (429)"),
        ),
        _ => (MediaFailureKind::Network, format!("HTTP {status}")),
    }
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
