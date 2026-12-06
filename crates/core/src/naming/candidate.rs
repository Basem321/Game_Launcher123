use super::NameNormalizer;
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NameCandidate {
    #[serde(rename = "Name", alias = "name")]
    pub name: String,
    #[serde(rename = "Reduced", alias = "reduced")]
    pub reduced: bool,
    #[serde(rename = "Kind", alias = "kind")]
    pub kind: String,
}

#[derive(Deserialize)]
struct FilterFile {
    #[serde(rename = "searchNoiseWords")]
    search_noise_words: Vec<String>,
}

static NOISE_WORDS: OnceLock<Vec<String>> = OnceLock::new();
const FILTERS_JSON: &str = include_str!("../../../../assets/name_filters.json");

pub struct NameCandidateGenerator;

impl NameCandidateGenerator {
    pub fn generate(raw_name: Option<&str>, max_candidates: usize) -> Vec<NameCandidate> {
        let Some(raw_name) = raw_name.filter(|name| !name.trim().is_empty()) else {
            return Vec::new();
        };
        if max_candidates == 0 {
            return Vec::new();
        }
        let full = clean_symbols(raw_name);
        if full.is_empty() {
            return Vec::new();
        }

        let mut result = Vec::new();
        let mut seen = Vec::<String>::new();
        add(&mut result, &mut seen, &full, false, "full");

        let without_brackets = clean_symbols(&strip_parentheticals(&full));
        if NameNormalizer::normalize(&full) != NameNormalizer::normalize(&without_brackets) {
            add(
                &mut result,
                &mut seen,
                &without_brackets,
                false,
                "without parentheses",
            );
        }

        let mut roots = vec![(full.clone(), "full")];
        for inner in parenthetical_contents(&full) {
            add(
                &mut result,
                &mut seen,
                &inner,
                false,
                "parenthetical content",
            );
            roots.push((clean_symbols(&inner), "parenthetical content"));
        }

        let mut parts = Vec::new();
        for (root, _) in &roots {
            for part in split_delimiters(root) {
                let clean = clean_symbols(&part);
                if clean.len() < 2 {
                    continue;
                }
                parts.push((clean.clone(), "separator part"));
                add(&mut result, &mut seen, &clean, false, "separator part");
            }
        }

        let noise = noise_words();
        for (root, _) in roots.iter().chain(parts.iter()) {
            let filtered = remove_noise_words(root, noise);
            if filtered.is_empty() {
                continue;
            }
            if NameNormalizer::normalize(root) != NameNormalizer::normalize(&filtered) {
                add(&mut result, &mut seen, &filtered, true, "noise-filtered");
            }
            let words: Vec<_> = filtered.split_whitespace().collect();
            for width in (1..=3.min(words.len())).rev() {
                for start in 0..=words.len() - width {
                    add(
                        &mut result,
                        &mut seen,
                        &words[start..start + width].join(" "),
                        true,
                        "filtered consecutive window",
                    );
                    if result.len() >= max_candidates {
                        result.truncate(max_candidates);
                        return result;
                    }
                }
            }
        }
        result.truncate(max_candidates);
        result
    }
}

fn add(
    result: &mut Vec<NameCandidate>,
    seen: &mut Vec<String>,
    value: &str,
    reduced: bool,
    kind: &str,
) {
    let candidate = clean_symbols(value)
        .trim_matches([' ', '-', ':', '|', ',', ';'])
        .to_owned();
    let normalized = NameNormalizer::normalize(&candidate);
    if normalized.encode_utf16().count() < 2 || seen.iter().any(|existing| existing == &normalized)
    {
        return;
    }
    seen.push(normalized);
    result.push(NameCandidate {
        name: candidate,
        reduced,
        kind: kind.to_owned(),
    });
}

fn clean_symbols(value: &str) -> String {
    let without_marks = value.replace(['™', '®', '©'], "");
    collapse_ws(&without_marks.replace(['_', '.'], " "))
}

fn collapse_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_parentheticals(value: &str) -> String {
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

fn parenthetical_contents(value: &str) -> Vec<String> {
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

fn split_delimiters(value: &str) -> Vec<String> {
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

fn noise_words() -> &'static [String] {
    NOISE_WORDS.get_or_init(|| {
        serde_json::from_str::<FilterFile>(FILTERS_JSON)
            .map(|file| file.search_noise_words)
            .unwrap_or_default()
    })
}

fn remove_noise_words(value: &str, noise_words: &[String]) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_candidate_cases_from_csharp_fixture() {
        #[derive(Deserialize)]
        struct Fixture {
            cases: Vec<Case>,
        }
        #[derive(Deserialize)]
        struct Case {
            input: String,
            max: usize,
            expected: Vec<NameCandidate>,
        }
        let fixture: Fixture = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/name_candidates.json"
        ))
        .unwrap();
        for case in fixture.cases {
            assert_eq!(
                NameCandidateGenerator::generate(Some(&case.input), case.max),
                case.expected,
                "{}",
                case.input
            );
        }
    }

    #[test]
    fn parenthetical_and_delimiter_candidates_match_csharp_order() {
        let actual = NameCandidateGenerator::generate(Some("Game One (Seamless Co-op)"), 6);
        assert_eq!(actual.len(), 5);
        assert_eq!(actual[1].name, "Game One");
        assert_eq!(actual[1].kind, "without parentheses");
        assert_eq!(actual[2].name, "Seamless Co-op");
        assert_eq!(actual[2].kind, "parenthetical content");
    }
}
