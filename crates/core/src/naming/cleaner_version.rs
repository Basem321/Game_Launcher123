//! Bracket and version-token stripping for `NameCleaner`.

use super::super::normalizer::collapse_ws;

pub(super) fn strip_brackets(s: &str) -> String {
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

pub(super) fn strip_version_tokens(s: &str) -> String {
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

pub(super) fn clean_for_similarity(s: &str) -> String {
    let filtered: String = s
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    collapse_ws(&filtered)
}
