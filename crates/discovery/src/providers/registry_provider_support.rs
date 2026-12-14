//! Name/publisher filtering helpers for `RegistryProvider`
//! (extracted to keep provider files focused).

const EXCLUDED_NAME_PARTS: &[&str] = &[
    "Driver",
    "Runtime",
    "Redistributable",
    "Visual C++",
    "DirectX",
    ".NET",
    "SDK",
    "Update for",
    "Hotfix",
    "Service Pack",
    "Security Update",
    "Graphics",
    "Intel(R)",
    "Realtek",
    "Audio",
    "Chipset",
    "Framework Service",
    "McAfee",
    "Antivirus",
    "Vanguard",
    "Git",
    "WinRAR",
    "7-Zip",
];
const EXCLUDED_LAUNCHERS: &[&str] = &[
    "Steam",
    "Riot Client",
    "Epic Games Launcher",
    "Battle.net",
    "EA",
    "EA Desktop",
    "Ubisoft Connect",
    "GOG GALAXY",
    "Origin",
    "Riot Vanguard",
];
pub(super) fn is_system_component(value: Option<u32>) -> bool {
    value == Some(1)
}

/// Whole-word publisher match for short tokens, substring for long
/// names (BUG-072).
pub(super) fn publisher_matches(publisher: &str, wanted: &str) -> bool {
    if wanted.len() <= 3 {
        publisher
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| token.eq_ignore_ascii_case(wanted))
    } else {
        publisher
            .to_ascii_lowercase()
            .contains(&wanted.to_ascii_lowercase())
    }
}

/// Parses a DisplayIcon value: quoted paths may contain commas;
/// unquoted values end at the first comma. `%VAR%` segments in REG_SZ
/// values are expanded from the environment (BUG-072).
pub(super) fn parse_display_icon(icon: &str) -> String {
    let trimmed = icon.trim();
    let path_part = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        trimmed.split(',').next().unwrap_or(trimmed)
    };
    let mut expanded = path_part.trim().to_owned();
    // Expand %NAME% for any env vars actually present (bounded loop).
    for _ in 0..16 {
        let Some(start) = expanded.find('%') else {
            break;
        };
        let Some(end_rel) = expanded[start + 1..].find('%') else {
            break;
        };
        let end = start + 1 + end_rel;
        let var = &expanded[start + 1..end];
        match std::env::var(var) {
            Ok(value) => {
                expanded = format!("{}{}{}", &expanded[..start], value, &expanded[end + 1..]);
            }
            Err(_) => break,
        }
    }
    expanded
}

/// Whole path-component check: installer caches live under a
/// literal `Package Cache` directory component.
pub(super) fn in_package_cache(path: &str) -> bool {
    path.split(['\\', '/'])
        .any(|component| component.eq_ignore_ascii_case("Package Cache"))
}

pub(super) fn is_excluded_name(name: &str) -> bool {
    // Registered services are not games: a standalone Service/Services
    // word in the Uninstall DisplayName (e.g. "GameSDK Service",
    // "Gaming Services") excludes the entry. Whole-word only, so
    // titles like "Serviceborne" survive; discovery from folders or
    // manual registration can still surface a genuine game whose
    // registered name contains the word.
    if name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| {
            token.eq_ignore_ascii_case("service") || token.eq_ignore_ascii_case("services")
        })
    {
        return true;
    }
    EXCLUDED_LAUNCHERS
        .iter()
        .any(|value| name.trim().eq_ignore_ascii_case(value))
        || EXCLUDED_NAME_PARTS.iter().any(|value| {
            // BUG-072: short parts ("Git", "SDK") match as whole words
            // so "Digital" is not excluded via the "git" inside it,
            // while "Example Git Runtime" still is.
            if value.len() <= 4 {
                name.split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|token| token.eq_ignore_ascii_case(value))
            } else {
                name.to_lowercase().contains(&value.to_lowercase())
            }
        })
}
