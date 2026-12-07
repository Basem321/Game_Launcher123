//! Raw-name text helpers used by `NameCandidateGenerator`.

use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct FilterFile {
    #[serde(rename = "searchNoiseWords")]
    search_noise_words: Vec<String>,
}

static NOISE_WORDS: OnceLock<Vec<String>> = OnceLock::new();
const FILTERS_JSON: &str = include_str!("../../../../assets/name_filters.json");

pub(super) fn clean_symbols(value: &str) -> String {
    let without_marks = value.replace(['™', '®', '©'], "");
    collapse_ws(&without_marks.replace(['_', '.'], " "))
}

fn collapse_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn strip_parentheticals(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::new();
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
    out
}

pub(super) fn parenthetical_contents(value: &str) -> Vec<String> {
    let chars: Vec<char> = value.chars().collect();
    let mut out = Vec::new();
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
                let inner: String = chars[i + 1..i + 1 + offset].iter().collect();
                if !inner.trim().is_empty() {
                    out.push(inner);
                }
                i += offset + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub(super) fn split_delimiters(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let delimiter_len = if chars[i] == '|' || chars[i] == ':' {
            1
        } else if chars[i].is_whitespace() {
            if chars.get(i + 1).is_some_and(|ch| *ch == '-' || *ch == '–')
                && chars.get(i + 2).is_some_and(|ch| ch.is_whitespace())
            {
                3
            } else {
                0
            }
        } else {
            0
        };
        if delimiter_len > 0 {
            parts.push(std::mem::take(&mut current));
            i += delimiter_len;
        } else {
            current.push(chars[i]);
            i += 1;
        }
    }
    parts.push(current);
    parts
}

pub(super) fn noise_words() -> &'static [String] {
    NOISE_WORDS.get_or_init(|| {
        serde_json::from_str::<FilterFile>(FILTERS_JSON)
            .map(|file| file.search_noise_words)
            .unwrap_or_default()
    })
}

pub(super) fn remove_noise_words(value: &str, noise_words: &[String]) -> String {
    let mut result = value.to_owned();
    let mut sorted = noise_words.to_vec();
    sorted.sort_by_key(|word| std::cmp::Reverse(word.len()));
    for word in sorted {
        result = replace_phrase(&result, &word);
    }
    collapse_ws(result.trim_matches([' ', '-', ':', '|', ',', ';']))
}

fn replace_phrase(value: &str, phrase: &str) -> String {
    if phrase.is_empty() {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len());
    let mut cursor = 0;
    let searchable = value.to_ascii_lowercase();
    let needle = phrase.to_ascii_lowercase();
    while cursor < value.len() {
        let found = searchable[cursor..]
            .match_indices(&needle)
            .find(|(offset, _)| {
                let start = cursor + offset;
                let end = start + phrase.len();
                boundary_before(value, start) && boundary_after(value, end)
            });
        let Some((offset, matched)) = found else {
            out.push_str(&value[cursor..]);
            break;
        };
        let start = cursor + offset;
        out.push_str(&value[cursor..start]);
        out.push(' ');
        cursor = start + matched.len();
    }
    out
}

fn boundary_before(value: &str, index: usize) -> bool {
    value[..index]
        .chars()
        .next_back()
        .is_none_or(|ch| !ch.is_alphanumeric())
}

fn boundary_after(value: &str, index: usize) -> bool {
    value[index..]
        .chars()
        .next()
        .is_none_or(|ch| !ch.is_alphanumeric())
}
