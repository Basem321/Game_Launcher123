//! Structural helpers for `RegistryProvider` (kept separate from the provider
//! loop so the discovery policy stays focused).

pub(super) fn is_system_component(value: Option<u32>) -> bool {
    value == Some(1)
}

/// Parses a DisplayIcon value: quoted paths may contain commas; unquoted
/// values end at the first comma. `%VAR%` segments in REG_SZ values are
/// expanded from the environment (BUG-072).
pub(super) fn parse_display_icon(icon: &str) -> String {
    let trimmed = icon.trim();
    let path_part = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        trimmed.split(',').next().unwrap_or(trimmed)
    };
    let mut expanded = path_part.trim().to_owned();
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

/// Whole path-component check: installer caches live under a literal
/// `Package Cache` directory component.
pub(super) fn in_package_cache(path: &str) -> bool {
    path.split(['\\', '/'])
        .any(|component| component.eq_ignore_ascii_case("Package Cache"))
}
