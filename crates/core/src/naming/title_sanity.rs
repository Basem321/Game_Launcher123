pub struct TitleSanity;

impl TitleSanity {
    pub fn is_sane_name(name: Option<&str>) -> bool {
        let value = name.unwrap_or("").trim();
        let utf16_len = value.encode_utf16().count();
        if !(2..=120).contains(&utf16_len) {
            return false;
        }
        if is_version_hash(value) || is_guid(value) || is_bare_hex(value) || is_digits_only(value) {
            return false;
        }
        const GENERIC: &[&str] = &[
            "game", "bin", "win64", "win32", "x64", "x86", "release", "build", "dist", "launcher",
            "player", "client", "shipping", "demo", "test", "data", "app",
        ];
        // BUG-052: a name is generic only when EVERY whitespace token
        // is generic ("game", "win64"). Legitimate titles containing a
        // generic word among real words stay sane; tab-separated
        // compounds are tokenized the same as space-separated ones.
        let tokens: Vec<String> = value
            .split_whitespace()
            .map(|word| word.trim_matches(['.', '_', '-']).to_ascii_lowercase())
            .collect();
        !(tokens.is_empty() || tokens.iter().all(|word| GENERIC.contains(&word.as_str())))
    }

    pub fn first_sane<'a>(
        candidates: impl IntoIterator<Item = Option<&'a str>>,
    ) -> Option<&'a str> {
        candidates
            .into_iter()
            .flatten()
            .find(|candidate| Self::is_sane_name(Some(candidate)))
            .map(str::trim)
    }
}

fn is_version_hash(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("version") else {
        return false;
    };
    let hash = rest.trim_start_matches(['-', '_', '.', ' ']);
    hash.len() >= 6 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_guid(value: &str) -> bool {
    let trimmed = value.trim().trim_matches(['{', '}', ' ']);
    if trimmed.len() == 32 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    let pieces: Vec<_> = trimmed.split('-').collect();
    matches!(pieces.as_slice(), [a,b,c,d,e]
        if [8,4,4,4,12].iter().zip([a,b,c,d,e]).all(|(len, part)| part.len() == *len && part.bytes().all(|b| b.is_ascii_hexdigit())))
}

fn is_bare_hex(value: &str) -> bool {
    let mut text = value.trim();
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        text = rest;
    }
    text.len() >= 12 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_digits_only(value: &str) -> bool {
    let mut has_digit = false;
    for ch in value.chars() {
        if ch.is_ascii_digit() {
            has_digit = true;
        } else if !ch.is_whitespace() && !matches!(ch, '.' | '_' | '+' | '-') {
            return false;
        }
    }
    has_digit
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        input: Option<String>,
        expected: bool,
    }

    #[test]
    fn generic_word_among_real_words_is_sane() {
        // BUG-052: only ALL-generic names are rejected.
        assert!(TitleSanity::is_sane_name(Some("Game of the Year Edition")));
        assert!(TitleSanity::is_sane_name(Some("Data Wing")));
        assert!(!TitleSanity::is_sane_name(Some("game")));
        assert!(!TitleSanity::is_sane_name(Some("Win64 Shipping")));
        assert!(!TitleSanity::is_sane_name(Some("game\twin64")));
    }

    #[test]
    fn title_sanity_matches_fixture() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../../tests/fixtures/title_sanity.json"))
                .unwrap();
        for case in fixture.cases {
            assert_eq!(
                TitleSanity::is_sane_name(case.input.as_deref()),
                case.expected,
                "{:?}",
                case.input
            );
        }
    }
}
