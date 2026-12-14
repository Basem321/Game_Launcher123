//! Valve Data Format (VDF/ACF) parser.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Section(VdfMap),
}

/// Case-insensitive key-value map (keys stored lowercased on lookup).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VdfMap {
    pub entries: BTreeMap<String, (String, VdfValue)>,
}

impl VdfMap {
    pub fn insert(&mut self, key: String, val: VdfValue) {
        self.entries.insert(key.to_ascii_lowercase(), (key, val));
    }

    pub fn get_section(&self, key: &str) -> Option<&VdfMap> {
        match self.entries.get(&key.to_ascii_lowercase()) {
            Some((_, VdfValue::Section(m))) => Some(m),
            _ => None,
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        match self.entries.get(&key.to_ascii_lowercase()) {
            Some((_, VdfValue::Str(s))) => Some(s.as_str()),
            _ => None,
        }
    }
}

pub struct VdfParser;

impl VdfParser {
    pub fn parse(text: &str) -> VdfMap {
        let mut root = VdfMap::default();
        if text.is_empty() {
            return root;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut idx = 0;
        parse_block(&chars, &mut idx, &mut root, 0);
        root
    }
}

/// Hard nesting limit (BUG-033): crafted/corrupt ACF files with deeply
/// nested braces previously recursed without bound and overflowed the
/// stack. Beyond the limit the remainder is consumed shallowly so the
/// partial map stays usable by providers.
const MAX_VDF_DEPTH: usize = 64;

fn parse_block(chars: &[char], idx: &mut usize, map: &mut VdfMap, depth: usize) {
    while *idx < chars.len() {
        skip_ws(chars, idx);
        if *idx >= chars.len() {
            break;
        }
        if chars[*idx] == '}' {
            *idx += 1;
            return;
        }
        let Some(key) = read_token(chars, idx) else {
            break;
        };
        // Conditional tokens like [$WIN32] annotate the following
        // key/value or section — they are not keys themselves.
        if key.starts_with("[$") {
            continue;
        }
        skip_ws(chars, idx);
        // Conditional between key and block/value: `"k" [$WIN32] { … }`.
        if *idx < chars.len() && chars[*idx] == '[' {
            let _ = read_token(chars, idx);
            skip_ws(chars, idx);
        }
        if *idx >= chars.len() {
            break;
        }
        if chars[*idx] == '{' {
            *idx += 1;
            let mut child = VdfMap::default();
            if depth < MAX_VDF_DEPTH {
                parse_block(chars, idx, &mut child, depth + 1);
                map.insert(key, VdfValue::Section(child));
            } else {
                skip_block(chars, idx);
            }
        } else {
            let val = read_token(chars, idx).unwrap_or_default();
            map.insert(key, VdfValue::Str(val));
        }
    }
}

/// Consumes a braced block without building it (depth-limit path).
fn skip_block(chars: &[char], idx: &mut usize) {
    let mut depth = 1usize;
    while *idx < chars.len() && depth > 0 {
        match chars[*idx] {
            '{' => depth += 1,
            '}' => depth -= 1,
            '"' => {
                // Skip quoted string contents (braces inside don't nest).
                *idx += 1;
                while *idx < chars.len() && chars[*idx] != '"' {
                    if chars[*idx] == '\\' {
                        *idx += 1;
                    }
                    *idx += 1;
                }
            }
            _ => {}
        }
        *idx += 1;
    }
}

fn read_token(chars: &[char], idx: &mut usize) -> Option<String> {
    skip_ws(chars, idx);
    if *idx >= chars.len() {
        return None;
    }
    if chars[*idx] == '"' {
        *idx += 1;
        let mut out = String::new();
        while *idx < chars.len() && chars[*idx] != '"' {
            if chars[*idx] == '\\' && *idx + 1 < chars.len() {
                let next = chars[*idx + 1];
                match next {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
                *idx += 2;
                continue;
            }
            out.push(chars[*idx]);
            *idx += 1;
        }
        if *idx < chars.len() {
            *idx += 1;
        }
        Some(out)
    } else {
        let start = *idx;
        while *idx < chars.len()
            && !matches!(chars[*idx], ' ' | '\t' | '\r' | '\n' | '{' | '}' | '"')
        {
            *idx += 1;
        }
        if *idx == start {
            None
        } else {
            Some(chars[start..*idx].iter().collect())
        }
    }
}

fn skip_ws(chars: &[char], idx: &mut usize) {
    while *idx < chars.len() {
        let c = chars[*idx];
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            *idx += 1;
            continue;
        }
        if c == '/' && *idx + 1 < chars.len() && chars[*idx + 1] == '/' {
            while *idx < chars.len() && chars[*idx] != '\n' {
                *idx += 1;
            }
            continue;
        }
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::VdfParser;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        vdf: String,
        path: Vec<String>,
        expected: String,
    }

    #[test]
    fn vdf_fixture_matches_parser_values() {
        let fixture: Fixture =
            serde_json::from_str(include_str!("../../../tests/fixtures/parsing.json")).unwrap();
        for case in fixture.cases {
            let mut current = VdfParser::parse(&case.vdf);
            for segment in &case.path[..case.path.len() - 1] {
                current = match current.get_section(segment) {
                    Some(section) => section.clone(),
                    None => panic!("missing VDF section {segment}"),
                };
            }
            assert_eq!(
                current.get_str(case.path.last().unwrap()),
                Some(case.expected.as_str())
            );
        }
    }

    #[test]
    fn acf_fixture_values_are_available_through_vdf_parser() {
        #[derive(Deserialize)]
        struct AcfFixture {
            cases: Vec<AcfCase>,
        }
        #[derive(Deserialize)]
        struct AcfCase {
            acf: String,
            expected: AcfExpected,
        }
        #[derive(Deserialize)]
        struct AcfExpected {
            appid: String,
            name: String,
            installdir: Option<String>,
            #[serde(rename = "stateFlags")]
            state_flags: String,
        }
        let fixture: AcfFixture =
            serde_json::from_str(include_str!("../../../tests/fixtures/acf.json")).unwrap();
        for case in fixture.cases {
            let root = VdfParser::parse(&case.acf);
            let app = root.get_section("AppState").unwrap();
            assert_eq!(app.get_str("appid"), Some(case.expected.appid.as_str()));
            assert_eq!(app.get_str("name"), Some(case.expected.name.as_str()));
            assert_eq!(
                app.get_str("installdir"),
                case.expected.installdir.as_deref()
            );
            assert_eq!(
                app.get_str("StateFlags"),
                Some(case.expected.state_flags.as_str())
            );
        }
    }

    #[test]
    fn deep_nesting_is_bounded_and_conditionals_skipped() {
        // BUG-033: 500 nested sections must not overflow the stack.
        let mut deep = String::from("\"root\" {");
        for _ in 0..500 {
            deep.push_str(" \"n\" {");
        }
        deep.push_str(" \"leaf\" \"x\" ");
        for _ in 0..501 {
            deep.push('}');
        }
        let parsed = VdfParser::parse(&deep);
        assert!(parsed.get_section("root").is_some());

        let conditional = "\"AppState\" [$WIN32] { \"appid\" \"440\" }";
        let parsed = VdfParser::parse(conditional);
        assert_eq!(
            parsed
                .get_section("AppState")
                .and_then(|s| s.get_str("appid")),
            Some("440")
        );
    }
}
