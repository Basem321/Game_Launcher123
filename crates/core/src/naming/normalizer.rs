//! Name normalization and identity matching.
const EDITION_PHRASES: &[&str] = &[
    "game of the year",
    "definitive edition",
    "complete edition",
    "enhanced edition",
    "ultimate edition",
    "deluxe edition",
    "premium edition",
    "standard edition",
    "goty edition",
    "collectors edition",
    "collector's edition",
    "edition",
    "goty",
    "remastered",
    "remaster",
    "deluxe",
    "definitive",
    "ultimate",
    "standard",
    "premium",
    "complete",
    "enhanced",
];

pub struct NameNormalizer;

impl NameNormalizer {
    pub fn normalize(name: &str) -> String {
        if name.trim().is_empty() {
            return String::new();
        }
        // BUG-034: same input bound as NameCleaner (512 chars).
        let truncated: String = name.chars().take(512).collect();
        let name: &str = &truncated;
        let mut s = name.to_lowercase().replace(['™', '®', '©'], "");
        strip_known_for_suffix(&mut s);
        // Strip punctuation to spaces for word-boundary phrase matching, keeping apostrophes for collector's
        let cleaned_words = strip_edition_words(&s);
        let filtered: String = cleaned_words
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect();
        let res = collapse_ws(&filtered);
        if !res.is_empty() {
            return res;
        }
        let fb: String = name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect();
        collapse_ws(&fb)
    }

    pub fn are_same_game(a: &str, b: &str) -> bool {
        if a.trim().is_empty() || b.trim().is_empty() {
            return false;
        }
        let na = Self::normalize(a);
        let nb = Self::normalize(b);
        !na.is_empty() && !nb.is_empty() && na == nb
    }

    pub fn clean_display(name: &str) -> String {
        if name.trim().is_empty() {
            return String::new();
        }
        name.replace(['™', '®', '©'], "").trim().to_string()
    }
}

fn strip_known_for_suffix(name: &mut String) {
    for (index, _) in name.match_indices(" for ") {
        let suffix = name[index + " for ".len()..].trim_start();
        let first = suffix.split_whitespace().next().unwrap_or_default();
        if matches!(first, "account" | "windows" | "pc") {
            name.truncate(index);
            return;
        }
    }
}

fn strip_edition_words(s: &str) -> String {
    // Tokenize at word boundaries (alphanumeric + '\'' stays together)
    let mut normalized_chars = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_alphanumeric() || c == '\'' {
            normalized_chars.push(c);
        } else {
            normalized_chars.push(' ');
        }
    }
    let tokens: Vec<&str> = normalized_chars.split_whitespace().collect();
    let mut i = 0;
    let mut kept = Vec::new();
    while i < tokens.len() {
        let mut matched_len = 0usize;
        for phrase in EDITION_PHRASES {
            let p_words: Vec<&str> = phrase.split_whitespace().collect();
            if i + p_words.len() <= tokens.len() && tokens[i..i + p_words.len()] == p_words[..] {
                matched_len = p_words.len();
                break;
            }
        }
        if matched_len > 0 {
            i += matched_len;
        } else {
            kept.push(tokens[i]);
            i += 1;
        }
    }
    kept.join(" ")
}

pub(super) fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::NameNormalizer;

    #[test]
    fn normalizer_handles_multiple_for_clauses() {
        assert_eq!(NameNormalizer::normalize("Halo for Windows"), "halo");
        assert_eq!(
            NameNormalizer::normalize("Need for Speed for PC"),
            "need for speed"
        );
        assert_eq!(
            NameNormalizer::normalize("Need for Speed"),
            "need for speed"
        );
    }
}
