//! Word tables and release-tag stripping for `title_derive`.

use super::super::companion::title_tokens;

pub(super) const RELEASE_TAG_PHRASES: &[&[&str]] = &[
    &["incl", "all", "dlc"],
    &["incl", "all", "dlcs"],
    &["include", "all", "dlc"],
    &["all", "dlc"],
    &["all", "dlcs"],
    &["digital", "deluxe", "edition"],
    &["digital", "deluxe"],
    &["deluxe", "edition"],
    &["free", "download"],
    &["fitgirl", "repacks"],
    &["repack", "games"],
];

pub(super) const RELEASE_TAG_WORDS: &[&str] = &[
    "repacklab",
    "repackgames",
    "fitgirl",
    "dodi",
    "steamrip",
    "ovagames",
    "ankergames",
    "elamigos",
    "skidrow",
    "codex",
    "plaza",
    "rune",
    "tenoke",
    "empress",
    "goldberg",
    "onlinefix",
    "reloaded",
    "cpy",
    "hoodlum",
    "razor1911",
    "moddable",
    "portable",
    "repack",
    "cracked",
    "crack",
    "preinstalled",
    "gog",
    "rip",
    "www",
    "com",
    "net",
    "org",
    "xyz",
];

pub(super) const GENERIC_PARENT_DIRS: &[&str] = &[
    "game",
    "games",
    "bin",
    "win64",
    "win32",
    "x64",
    "x86",
    "binaries",
    "content",
    "common",
    "steamapps",
    "program files",
    "program files (x86)",
    "xboxgames",
    "pc games",
    "my games",
    "desktop",
    "documents",
    "downloads",
];

pub(super) fn strip_brackets(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' | '[' | '{' => {
                depth += 1;
                out.push(' ');
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

pub(super) fn is_version_like(tok: &str) -> bool {
    let lower = tok.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix('v') else {
        return false;
    };
    !rest.is_empty()
        && rest.bytes().next().is_some_and(|b| b.is_ascii_digit())
        && rest
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b'_')
}

pub(super) fn number_word_to_digit(token: &str) -> &str {
    match token {
        "zero" => "0",
        "one" => "1",
        "two" => "2",
        "three" => "3",
        "four" => "4",
        "five" => "5",
        "six" => "6",
        "seven" => "7",
        "eight" => "8",
        "nine" => "9",
        "ten" => "10",
        other => other,
    }
}

pub(super) fn tokens_with_digits(s: &str) -> Vec<String> {
    title_tokens(s)
        .into_iter()
        .map(|t| number_word_to_digit(&t).to_owned())
        .collect()
}

pub(super) fn dir_segments(install_dir: &str, exe_path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let base = if !install_dir.trim().is_empty() {
        install_dir.trim()
    } else if let Some((parent, _)) = exe_path.trim().rsplit_once(['\\', '/']) {
        parent
    } else {
        return out;
    };
    for seg in base.replace('/', "\\").split('\\').rev() {
        let s = seg.trim();
        if s.is_empty() || s.ends_with(':') {
            continue;
        }
        let low = s.to_ascii_lowercase();
        if GENERIC_PARENT_DIRS.contains(&low.as_str()) {
            continue;
        }
        out.push(s.to_owned());
        if out.len() >= 3 {
            break;
        }
    }
    out
}
