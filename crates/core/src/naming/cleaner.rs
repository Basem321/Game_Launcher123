//! Name cleaning and executable-name helpers.

#[path = "cleaner_tables.rs"]
mod tables;
#[path = "cleaner_version.rs"]
mod version;

use tables::{GENERIC_EXE_NAMES, JUNK_WORDS, RELEASE_GROUPS};
use version::{clean_for_similarity, strip_brackets, strip_version_tokens};

pub struct NameCleaner;

impl NameCleaner {
    pub fn clean(raw_name: &str) -> String {
        if raw_name.trim().is_empty() {
            return String::new();
        }
        // BUG-034: bound work on adversarial/corrupt manifest names —
        // real titles are far below this; the quadratic helpers below
        // never see unbounded input.
        let truncated: String = raw_name.chars().take(512).collect();
        let raw_name: &str = &truncated;
        // 1. Strip bracketed blocks [...] (...) {...}
        let s = strip_brackets(raw_name);
        // 2. Replace '.' and '_' with spaces (while stripping version tokens)
        let s = strip_version_tokens(&s);
        let s = s.replace(['.', '_'], " ");
        // 3. Remove ™, ®, ©
        let s = s.replace(['™', '®', '©'], "");
        // 4. Tokenize on spaces, '-', '—', '/', '\\'
        let mut kept = Vec::new();
        for tok in s.split([' ', '-', '—', '/', '\\']) {
            let trimmed =
                tok.trim_matches(|c| matches!(c, '-' | ':' | ';' | ',' | '|' | '+' | '~'));
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if RELEASE_GROUPS.contains(&lower.as_str()) || JUNK_WORDS.contains(&lower.as_str()) {
                continue;
            }
            kept.push(trimmed);
        }
        kept.join(" ")
            .trim_matches(|c| matches!(c, ' ' | '-' | ':' | ';' | ',' | '|'))
            .to_string()
    }

    pub fn is_generic_exe_name(exe_name: &str) -> bool {
        let trimmed = exe_name.trim();
        if trimmed.is_empty() {
            return true;
        }
        let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
        let stem = base
            .get(..base.len().saturating_sub(4))
            .filter(|_| {
                base.get(base.len().saturating_sub(4)..)
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(".exe"))
            })
            .unwrap_or(base)
            .trim();
        if stem.len() <= 2 {
            return true;
        }
        let lower = stem.to_ascii_lowercase();
        if GENERIC_EXE_NAMES.contains(&lower.as_str()) {
            return true;
        }
        lower.ends_with("shipping") || lower.ends_with("-shipping") || lower.ends_with("_shipping")
    }

    pub fn levenshtein_similarity(source: &str, target: &str) -> f64 {
        if source.trim().is_empty() && target.trim().is_empty() {
            return 1.0;
        }
        if source.trim().is_empty() || target.trim().is_empty() {
            return 0.0;
        }
        let s = clean_for_similarity(source);
        let t = clean_for_similarity(target);
        if s == t {
            return 1.0;
        }
        let sc: Vec<char> = s.chars().collect();
        let tc: Vec<char> = t.chars().collect();
        let n = sc.len();
        let m = tc.len();
        if n == 0 || m == 0 {
            return 0.0;
        }
        let mut dp = vec![vec![0usize; m + 1]; n + 1];
        for (i, row) in dp.iter_mut().enumerate().take(n + 1) {
            row[0] = i;
        }
        for (j, cell) in dp[0].iter_mut().enumerate() {
            *cell = j;
        }
        for i in 1..=n {
            for j in 1..=m {
                let cost = usize::from(sc[i - 1] != tc[j - 1]);
                dp[i][j] = (dp[i - 1][j] + 1)
                    .min(dp[i][j - 1] + 1)
                    .min(dp[i - 1][j - 1] + cost);
            }
        }
        let max_len = n.max(m) as f64;
        1.0 - (dp[n][m] as f64 / max_len)
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::NameCleaner;
    use crate::naming::{GameIdentityGate, NameNormalizer};
    use serde::Deserialize;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fixture {
        clean: Vec<Clean>,
        generic_exe: Vec<GenericExe>,
        normalize: Vec<Normalize>,
        same_game: Vec<SameGame>,
        clean_display: Vec<CleanDisplay>,
        similarity: Vec<Similarity>,
        drop_not_a_game: Vec<DropCase>,
        placeholder: Vec<Placeholder>,
    }
    #[derive(Deserialize)]
    struct Clean {
        input: String,
        expected: String,
    }
    #[derive(Deserialize)]
    struct GenericExe {
        exe: String,
        expected: bool,
    }
    #[derive(Deserialize)]
    struct Normalize {
        input: String,
        expected: String,
    }
    #[derive(Deserialize)]
    struct SameGame {
        a: String,
        b: String,
        expected: bool,
    }
    #[derive(Deserialize)]
    struct CleanDisplay {
        input: String,
        expected: String,
    }
    #[derive(Deserialize)]
    struct Similarity {
        source: String,
        target: String,
        expected: f64,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DropCase {
        is_manual: bool,
        has_manual_override: bool,
        steam_not_found: bool,
        igdb_not_found: bool,
        expected: bool,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Placeholder {
        name: Option<String>,
        app_id: Option<String>,
        expected: bool,
    }

    #[test]
    fn naming_fixture_matches_outputs() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../../tests/fixtures/naming.json")).unwrap();
        for case in fixture.clean {
            assert_eq!(
                NameCleaner::clean(&case.input),
                case.expected,
                "{}",
                case.input
            );
        }
        for case in fixture.generic_exe {
            assert_eq!(
                NameCleaner::is_generic_exe_name(&case.exe),
                case.expected,
                "{}",
                case.exe
            );
        }
        for case in fixture.normalize {
            assert_eq!(
                NameNormalizer::normalize(&case.input),
                case.expected,
                "{}",
                case.input
            );
        }
        for case in fixture.same_game {
            assert_eq!(
                NameNormalizer::are_same_game(&case.a, &case.b),
                case.expected
            );
        }
        for case in fixture.clean_display {
            assert_eq!(NameNormalizer::clean_display(&case.input), case.expected);
        }
        for case in fixture.similarity {
            assert!(
                (NameCleaner::levenshtein_similarity(&case.source, &case.target) - case.expected)
                    .abs()
                    < 1e-9
            );
        }
        for case in fixture.drop_not_a_game {
            assert_eq!(
                GameIdentityGate::should_drop_as_not_a_game(
                    case.is_manual,
                    case.has_manual_override,
                    case.steam_not_found,
                    case.igdb_not_found
                ),
                case.expected
            );
        }
        for case in fixture.placeholder {
            assert_eq!(
                GameIdentityGate::is_placeholder_title(
                    case.name.as_deref(),
                    case.app_id.as_deref()
                ),
                case.expected
            );
        }
    }
}
