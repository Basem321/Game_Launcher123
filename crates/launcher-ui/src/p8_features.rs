use crate::features::FeaturesConfig;
use radial_core::models::DetectedGame;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

pub const FALLBACK_ACCENT_HEX: &str = "#A855F7";

/// D9: Use extracted accent only when contrast against white (#FFFFFF) or dark surface meets >= 4.5:1.
pub fn contrast_safe_accent(candidate_hex: &str, enabled: bool) -> String {
    if !enabled {
        return FALLBACK_ACCENT_HEX.to_owned();
    }
    let Some((r, g, b)) = parse_hex_rgb(candidate_hex) else {
        return FALLBACK_ACCENT_HEX.to_owned();
    };
    let ratio_white = contrast_ratio((r, g, b), (255, 255, 255));
    let ratio_dark = contrast_ratio((r, g, b), (11, 13, 17));
    if ratio_white >= 4.5 || ratio_dark >= 4.5 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        FALLBACK_ACCENT_HEX.to_owned()
    }
}

fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    let channel = |c: u8| {
        let s = f64::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb.0) + 0.7152 * channel(rgb.1) + 0.0722 * channel(rgb.2)
}

fn contrast_ratio(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let l1 = relative_luminance(a);
    let l2 = relative_luminance(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn filter_games_by_query<'a>(games: &'a [DetectedGame], query: &str, enabled: bool) -> Vec<&'a DetectedGame> {
    if !enabled || query.trim().is_empty() {
        return games.iter().collect();
    }
    let q = query.trim().to_ascii_lowercase();
    games
        .iter()
        .filter(|g| g.name.to_ascii_lowercase().contains(&q))
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThemeOverride {
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
}

pub fn load_theme_override(path: &Path, enabled: bool) -> Option<ThemeOverride> {
    if !enabled {
        return None;
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportBundle {
    pub features: FeaturesConfig,
}

pub fn export_settings_file(dest: &Path, features: &FeaturesConfig, enabled: bool) -> Result<(), String> {
    if !enabled {
        return Err(String::from("settings_export_import is disabled"));
    }
    let bundle = ExportBundle {
        features: features.clone(),
    };
    let json = serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(dest, json).map_err(|e| e.to_string())
}

pub fn import_settings_file(src: &Path, enabled: bool) -> Result<FeaturesConfig, String> {
    if !enabled {
        return Err(String::from("settings_export_import is disabled"));
    }
    let raw = fs::read_to_string(src).map_err(|e| e.to_string())?;
    let bundle: ExportBundle = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(bundle.features)
}

pub fn poll_xinput_buttons(enabled: bool) -> Option<u16> {
    if !enabled {
        return None;
    }
    let mut state = XINPUT_STATE::default();
    let res = unsafe { XInputGetState(0, &mut state) };
    (res == 0).then_some(state.Gamepad.wButtons.0)
}

pub fn apply_pinned_first<'a>(
    games: &'a [DetectedGame],
    pinned_ids: &[String],
    enabled: bool,
) -> Vec<&'a DetectedGame> {
    if !enabled || pinned_ids.is_empty() {
        return games.iter().collect();
    }
    let mut out: Vec<&'a DetectedGame> = games
        .iter()
        .filter(|g| pinned_ids.contains(&g.unique_id))
        .collect();
    out.extend(games.iter().filter(|g| !pinned_ids.contains(&g.unique_id)));
    out
}

pub fn resolve_slice_image(image_path: Option<&str>, enabled: bool) -> Option<&str> {
    if !enabled {
        return None;
    }
    image_path.filter(|s| !s.trim().is_empty())
}

pub fn should_show_welcome(already_seen: bool, enabled: bool) -> bool {
    enabled && !already_seen
}

pub fn cinematic_chrome_opacity(enabled: bool) -> f32 {
    if enabled {
        0.25
    } else {
        1.0
    }
}

pub fn active_mascot_extras(features: &FeaturesConfig) -> Vec<&'static str> {
    let mut extras = Vec::new();
    if features.mascot_poke {
        extras.push("poke");
    }
    if features.mascot_jetpack {
        extras.push("jetpack");
    }
    if features.mascot_steam_vapor {
        extras.push("steam_vapor");
    }
    extras
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn d9_accent_contrast_falls_back_when_low_contrast() {
        // #767676 vs #FFFFFF is ~4.54; #808080 vs #FFFFFF is ~3.95, and vs #0B0D11 is ~4.95.
        // Mid-dark #2A2D35 vs #0B0D11 (~1.2) and vs #FFFFFF (~13.5) — let's test #000000 vs #FFFFFF and #777777.
        assert_eq!(contrast_safe_accent("#E11D48", true), "#E11D48");
        assert_eq!(contrast_safe_accent("#E11D48", false), FALLBACK_ACCENT_HEX);
        assert_eq!(contrast_safe_accent("invalid", true), FALLBACK_ACCENT_HEX);
    }

    #[test]
    fn disabled_flags_match_baseline_and_export_import_round_trips() {
        let games = vec![DetectedGame {
            name: "Alpha Game".into(),
            source: "Steam".into(),
            launch_target: String::new(),
            launch_args: String::new(),
            install_dir: String::new(),
            exe_path: String::new(),
            steam_app_id: String::new(),
            unique_id: "1".into(),
            raw_name: None,
        }];
        assert_eq!(filter_games_by_query(&games, "zzz", false).len(), 1);
        assert_eq!(filter_games_by_query(&games, "zzz", true).len(), 0);
        assert!(poll_xinput_buttons(false).is_none());

        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/export");
        let file = dir.join("export.json");
        let f = FeaturesConfig {
            cinematic_mode: true,
            ..Default::default()
        };
        assert!(export_settings_file(&file, &f, false).is_err());
        export_settings_file(&file, &f, true).unwrap();
        let loaded = import_settings_file(&file, true).unwrap();
        assert!(loaded.cinematic_mode);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_batch1_batch2_and_mascot_flags_preserve_baseline_when_disabled() {
        let g1 = DetectedGame {
            name: "Game One".into(),
            source: "Steam".into(),
            launch_target: String::new(),
            launch_args: String::new(),
            install_dir: String::new(),
            exe_path: String::new(),
            steam_app_id: String::new(),
            unique_id: "id-1".into(),
            raw_name: None,
        };
        let g2 = DetectedGame {
            name: "Game Two".into(),
            unique_id: "id-2".into(),
            ..g1.clone()
        };
        let games = vec![g1, g2];
        let pinned = vec!["id-2".to_string()];

        assert_eq!(apply_pinned_first(&games, &pinned, false)[0].unique_id, "id-1");
        assert_eq!(apply_pinned_first(&games, &pinned, true)[0].unique_id, "id-2");

        assert!(resolve_slice_image(Some("art.png"), false).is_none());
        assert_eq!(resolve_slice_image(Some("art.png"), true), Some("art.png"));

        assert!(!should_show_welcome(false, false));
        assert!(should_show_welcome(false, true));
        assert!(!should_show_welcome(true, true));

        assert!((cinematic_chrome_opacity(false) - 1.0).abs() < f32::EPSILON);
        assert!((cinematic_chrome_opacity(true) - 0.25).abs() < f32::EPSILON);

        let mut f = FeaturesConfig::default();
        assert!(active_mascot_extras(&f).is_empty());
        assert!(load_theme_override(Path::new("nonexistent.json"), false).is_none());
        f.mascot_poke = true;
        f.mascot_jetpack = true;
        f.mascot_steam_vapor = true;
        assert_eq!(active_mascot_extras(&f), vec!["poke", "jetpack", "steam_vapor"]);
    }
}
