//! Valve Data Format (VDF/ACF) parser matching C# `Core/Parsing/VdfParser.cs`.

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
        parse_block(&chars, &mut idx, &mut root);
        root
    }
}

fn parse_block(chars: &[char], idx: &mut usize, map: &mut VdfMap) {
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
        skip_ws(chars, idx);
        if *idx >= chars.len() {
            break;
        }
        if chars[*idx] == '{' {
            *idx += 1;
            let mut child = VdfMap::default();
            parse_block(chars, idx, &mut child);
            map.insert(key, VdfValue::Section(child));
        } else {
            let val = read_token(chars, idx).unwrap_or_default();
            map.insert(key, VdfValue::Str(val));
        }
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
