//! Name cleaning and executable-name helpers.
use super::normalizer::collapse_ws;

const RELEASE_GROUPS: &[&str] = &[
    "codex",
    "skidrow",
    "reloaded",
    "cpy",
    "empress",
    "rune",
    "tenoke",
    "flt",
    "plaza",
    "fitgirl",
    "dodi",
    "razor1911",
    "hoodlum",
    "goldberg",
    "darksiders",
    "prophet",
    "deviance",
    "tinyiso",
    "fairlight",
    "kaos",
    "elamigos",
    "chowdhury",
    "onlinefix",
    "ali213",
    "3dm",
    "vace",
    "chronos",
    "doge",
    "simplex",
    "segiso",
    "steampunks",
    "baldman",
    "conspir4cy",
    "0x0007",
    "i_know",
    "hi2u",
    "postmortem",
    "bat",
    "vrex",
    "anomaly",
    "unleashed",
    "gog",
    "steam",
    "epic",
    "uplay",
    "origin",
];

const JUNK_WORDS: &[&str] = &[
    "repack",
    "portable",
    "multi",
    "multi1",
    "multi2",
    "multi3",
    "multi4",
    "multi5",
    "multi6",
    "multi7",
    "multi8",
    "multi9",
    "multi10",
    "multi11",
    "multi12",
    "setup",
    "crack",
    "cracked",
    "fixed",
    "fix",
    "hotfix",
    "patch",
    "edition",
    "goty",
    "deluxe",
    "ultimate",
    "definitive",
    "enhanced",
    "remastered",
    "remaster",
    "collection",
    "bundle",
    "complete",
    "trainer",
    "rip",
    "unpacked",
    "directors cut",
    "director's cut",
    "bonus",
    "soundtrack",
    "ost",
    "dlc",
    "dlcs",
    "expansion",
    "steamrip",
    "repack-games",
    "fitgirl-repacks",
    "free-download",
];

const GENERIC_EXE_NAMES: &[&str] = &[
    "game",
    "launcher",
    "start",
    "play",
    "main",
    "shipping",
    "bin",
    "app",
    "client",
    "win64",
    "win32",
    "boot",
    "run",
    "loader",
    "crashreport",
    "unins000",
    "uninstall",
];

pub struct NameCleaner;

impl NameCleaner {
    pub fn clean(raw_name: &str) -> String {
        if raw_name.trim().is_empty() {
            return String::new();
        }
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

fn strip_brackets(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut stack = Vec::<(char, usize)>::new();
    let mut blocks = Vec::<(usize, usize)>::new();
    for (index, ch) in chars.iter().copied().enumerate() {
        let close = match ch {
            '[' => Some(']'),
            '(' => Some(')'),
            '{' => Some('}'),
            _ => None,
        };
        if let Some(close) = close {
            stack.push((close, index));
        } else if stack.last().is_some_and(|(close, _)| *close == ch) {
            let (_, start) = stack.pop().expect("stack checked above");
            if stack.is_empty() {
                blocks.push((start, index));
            }
        }
    }

    if blocks.is_empty() {
        return s.to_string();
    }
    blocks.sort_unstable_by_key(|(start, _)| *start);
    let mut out = String::with_capacity(s.len());
    let mut block_index = 0;
    let mut index = 0;
    while index < chars.len() {
        if block_index < blocks.len() && index == blocks[block_index].0 {
            out.push(' ');
            index = blocks[block_index].1 + 1;
            block_index += 1;
        } else {
            out.push(chars[index]);
            index += 1;
        }
    }
    out
}

fn strip_version_tokens(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let token_start = if is_version_boundary(chars[i]) {
            i + 1
        } else {
            i
        };
        if i == 0 || is_version_boundary(chars[i]) {
            if let Some(end) = version_token_end(&chars, token_start) {
                if end == chars.len() || is_version_boundary(chars[end]) {
                    out.push(' ');
                    i = if end < chars.len() { end + 1 } else { end };
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_version_boundary(c: char) -> bool {
    c.is_whitespace() || matches!(c, '.' | '_' | '-' | '(' | '[' | '{' | ')' | ']' | '}')
}

fn version_token_end(chars: &[char], start: usize) -> Option<usize> {
    let remaining: String = chars[start..].iter().collect();
    let lower = remaining.to_ascii_lowercase();
    let prefix_len = ["build", "update", "patch", "version"]
        .iter()
        .find(|prefix| lower.starts_with(**prefix))
        .map(|prefix| {
            let mut pos = prefix.len();
            while pos < chars.len() - start
                && (chars[start + pos].is_whitespace() || matches!(chars[start + pos], '.' | '_'))
            {
                pos += 1;
            }
            pos
        });
    let mut pos = if let Some(pos) = prefix_len {
        if pos == 0
            || !chars[start + pos..]
                .first()
                .is_some_and(char::is_ascii_digit)
        {
            return None;
        }
        pos
    } else if lower.starts_with('v') && chars.get(start + 1).is_some_and(char::is_ascii_digit) {
        1
    } else {
        return None;
    };

    pos = consume_digits(chars, start, pos);
    while start + pos < chars.len()
        && matches!(chars[start + pos], '.' | '_')
        && chars.get(start + pos + 1).is_some_and(char::is_ascii_digit)
    {
        pos = consume_digits(chars, start, pos + 1);
    }
    Some(start + pos)
}

fn consume_digits(chars: &[char], start: usize, mut pos: usize) -> usize {
    while chars.get(start + pos).is_some_and(char::is_ascii_digit) {
        pos += 1;
    }
    pos
}

fn clean_for_similarity(s: &str) -> String {
    let filtered: String = s
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    collapse_ws(&filtered)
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
    fn naming_fixture_matches_csharp_outputs() {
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
