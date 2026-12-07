use super::NameNormalizer;
use candidate_text::{
    clean_symbols, noise_words, parenthetical_contents, remove_noise_words, split_delimiters,
    strip_parentheticals,
};
use serde::Deserialize;

#[path = "candidate_text.rs"]
mod candidate_text;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NameCandidate {
    #[serde(rename = "Name", alias = "name")]
    pub name: String,
    #[serde(rename = "Reduced", alias = "reduced")]
    pub reduced: bool,
    #[serde(rename = "Kind", alias = "kind")]
    pub kind: String,
}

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
