use ferrisetw::parser::Parser;
use radial_ipc::{GuardEvent, GuardEventEnvelope};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq)]
struct ProcessStartPayload {
    pid: u32,
    image_path: String,
    exe_name: String,
    parent_process_id: u32,
    start_time: u64,
}

pub(super) fn parse_record(
    event_id: u16,
    parser: &Parser<'_, '_>,
    event_timestamp: u64,
    starts: &mut HashMap<u32, u64>,
) -> Option<GuardEventEnvelope> {
    let mut fields = Map::new();
    insert_u32(
        parser,
        &mut fields,
        "ProcessId",
        &["ProcessId", "ProcessID", "PID"],
    );
    insert_u32(
        parser,
        &mut fields,
        "ParentProcessId",
        &["ParentProcessId", "ParentProcessID", "ParentId", "ParentID"],
    );
    insert_string(
        parser,
        &mut fields,
        "ImageName",
        &["ImageName", "ImageFileName", "ImagePath", "ProcessName"],
    );
    parse_payload(event_id, &Value::Object(fields), event_timestamp, starts)
}

fn insert_u32(parser: &Parser<'_, '_>, fields: &mut Map<String, Value>, key: &str, names: &[&str]) {
    for name in names {
        if let Ok(value) = parser.try_parse::<u32>(name) {
            fields.insert(key.into(), Value::from(value));
            return;
        }
    }
}

fn insert_string(
    parser: &Parser<'_, '_>,
    fields: &mut Map<String, Value>,
    key: &str,
    names: &[&str],
) {
    for name in names {
        if let Ok(value) = parser.try_parse::<String>(name) {
            fields.insert(key.into(), Value::from(value));
            return;
        }
    }
}

fn parse_payload(
    event_id: u16,
    payload: &Value,
    event_timestamp: u64,
    starts: &mut HashMap<u32, u64>,
) -> Option<GuardEventEnvelope> {
    match event_id {
        1 => {
            let started = parse_start(payload, event_timestamp)?;
            starts.insert(started.pid, started.start_time);
            Some(GuardEventEnvelope::new(GuardEvent::ProcessStarted {
                pid: started.pid,
                parent_pid: started.parent_process_id,
                image_path: started.image_path,
                exe_name: started.exe_name,
                start_time: started.start_time,
            }))
        }
        2 => {
            let pid = field_u32(payload, &["ProcessId", "ProcessID", "PID"])?;
            let start_time = starts.remove(&pid).unwrap_or(0);
            Some(GuardEventEnvelope::new(GuardEvent::ProcessStopped {
                pid,
                start_time,
            }))
        }
        _ => None,
    }
}

fn parse_start(payload: &Value, start_time: u64) -> Option<ProcessStartPayload> {
    let pid = field_u32(payload, &["ProcessId", "ProcessID", "PID"])?;
    let image_path = field_string(
        payload,
        &["ImageName", "ImageFileName", "ImagePath", "ProcessName"],
    )?;
    let exe_name = field_string(payload, &["ExeName"])
        .or_else(|| image_path.rsplit(['\\', '/']).next().map(str::to_owned))?;
    let parent_process_id = field_u32(
        payload,
        &["ParentProcessId", "ParentProcessID", "ParentId", "ParentID"],
    )?;
    Some(ProcessStartPayload {
        pid,
        image_path,
        exe_name,
        parent_process_id,
        start_time,
    })
}

fn field_u32(value: &Value, aliases: &[&str]) -> Option<u32> {
    aliases.iter().find_map(|alias| {
        value.as_object()?.iter().find_map(|(key, value)| {
            (normalize(key) == normalize(alias))
                .then(|| {
                    value
                        .as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .or_else(|| value.as_str()?.parse().ok())
                })
                .flatten()
        })
    })
}

fn field_string(value: &Value, aliases: &[&str]) -> Option<String> {
    aliases.iter().find_map(|alias| {
        value.as_object()?.iter().find_map(|(key, value)| {
            (normalize(key) == normalize(alias))
                .then(|| value.as_str().map(str::to_owned))
                .flatten()
        })
    })
}

fn normalize(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kernel_process_start_fixture_from_payload_fields() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/kernel_process_start.json"
        ))
        .unwrap();
        let mut starts = HashMap::new();
        let event = parse_payload(1, &fixture, 123_456, &mut starts).unwrap();
        assert_eq!(
            event.event,
            GuardEvent::ProcessStarted {
                pid: 4242,
                parent_pid: 1200,
                image_path: r"C:\Games\Example\example.exe".into(),
                exe_name: "example.exe".into(),
                start_time: 123_456,
            }
        );
        let parsed = parse_start(&fixture, 123_456).unwrap();
        assert_eq!(parsed.parent_process_id, 1200);
        assert_eq!(starts.get(&4242), Some(&123_456));
    }

    #[test]
    fn process_stop_uses_correlated_start_time_and_payload_pid() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/kernel_process_stop.json"
        ))
        .unwrap();
        let mut starts = HashMap::from([(4242, 123_456)]);
        assert_eq!(
            parse_payload(2, &fixture, 789_000, &mut starts)
                .unwrap()
                .event,
            GuardEvent::ProcessStopped {
                pid: 4242,
                start_time: 123_456,
            }
        );
        assert!(!starts.contains_key(&4242));
    }

    #[test]
    fn process_stop_uses_zero_when_service_has_no_start_record() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/kernel_process_stop.json"
        ))
        .unwrap();
        assert_eq!(
            parse_payload(2, &fixture, 789_000, &mut HashMap::new())
                .unwrap()
                .event,
            GuardEvent::ProcessStopped {
                pid: 4242,
                start_time: 0
            }
        );
    }
}
