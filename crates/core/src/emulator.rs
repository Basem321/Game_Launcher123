//! Read-only emulator and placeholder AppID indicators shared with the C# resolver.

pub const CONFIG_FILES: &[&str] = &[
    "steam_appid.txt",
    "steam_emu.ini",
    "ColdClientLoader.ini",
    "cream_api.ini",
    "configs.app.ini",
];

pub struct EmulatorDetector;

impl EmulatorDetector {
    pub fn is_config_file(file_name: &str) -> bool {
        CONFIG_FILES
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(file_name))
    }

    pub fn read_app_id(file_name: &str, content: &str) -> Option<String> {
        if file_name.eq_ignore_ascii_case("steam_appid.txt") {
            let digits: String = content
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            return normalize_app_id(digits);
        }
        content.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            if !key.trim().eq_ignore_ascii_case("appid") {
                return None;
            }
            let digits: String = value
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            normalize_app_id(digits)
        })
    }

    pub fn is_trusted_app_id(app_id: Option<&str>) -> bool {
        app_id.map(str::trim).is_some_and(|value| {
            !value.is_empty() && value != "480" && value.parse::<u64>().is_ok_and(|id| id > 0)
        })
    }
}

fn normalize_app_id(digits: String) -> Option<String> {
    digits.parse::<i32>().ok().map(|value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::EmulatorDetector;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }
    #[derive(Deserialize)]
    struct Case {
        file: String,
        content: String,
        detected: bool,
        #[serde(rename = "appId")]
        app_id: Option<String>,
        trusted: bool,
    }

    #[test]
    fn emulator_indicators_match_csharp_fixture() {
        let fixture: Fixture = serde_json::from_str(include_str!(
            "../../../tests/fixtures/emulator_detection.json"
        ))
        .unwrap();
        for case in fixture.cases {
            assert_eq!(
                EmulatorDetector::is_config_file(&case.file),
                case.detected,
                "{}",
                case.file
            );
            let app_id = EmulatorDetector::read_app_id(&case.file, &case.content);
            assert_eq!(app_id, case.app_id, "{}", case.file);
            assert_eq!(
                EmulatorDetector::is_trusted_app_id(app_id.as_deref()),
                case.trusted,
                "{}",
                case.file
            );
        }
    }
}
