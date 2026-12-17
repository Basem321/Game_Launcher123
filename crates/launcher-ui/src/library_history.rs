use super::data_dir;
use radial_media::time::{format_iso_utc_ms, Clock, SystemClock};

pub(super) fn record_launch_history(unique_id: &str) {
    let path = data_dir().join("launch_history.json");
    let uid = unique_id.to_owned();
    // BUG-090: single locked read-modify-write (no read-then-write race).
    // Best-effort as before: a corrupt file is preserved by the store and
    // the error is intentionally not propagated to the launch path.
    let _ = crate::json_store::update_json_object(&path, |history| {
        let entry = history.entry(uid.clone()).or_insert_with(|| {
            serde_json::json!({
                "uniqueId": uid,
                "lastLaunchedUtc": null,
                "launchCount": 0,
                "minutes": 0.0
            })
        });
        let Some(object) = entry.as_object_mut() else {
            return Ok(());
        };
        object.insert("uniqueId".to_owned(), serde_json::json!(unique_id));
        object.insert(
            "lastLaunchedUtc".to_owned(),
            serde_json::json!(format_iso_utc_ms(SystemClock.now_unix_ms())),
        );
        let count = object
            .get("launchCount")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        object.insert(
            "launchCount".to_owned(),
            serde_json::json!(count.saturating_add(1)),
        );
        object
            .entry("minutes".to_owned())
            .or_insert(serde_json::json!(0.0));
        Ok(())
    });
}

fn local_year_month() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}", st.wYear, st.wMonth)
}

pub(super) fn record_group_launch(label: &str) {
    let label = label.trim();
    let Some(groups_dir) = dirs::document_dir().map(|path| path.join("Game Groups")) else {
        return;
    };
    if label.is_empty() {
        return;
    }
    let path = groups_dir.join("_launches.json");
    let month = local_year_month();
    let label_owned = label.to_owned();
    // BUG-090: locked atomic update instead of unlocked read-overwrite.
    let _ = crate::json_store::update_json_object(&path, |obj| {
        let mut root = serde_json::Value::Object(obj.clone());
        update_group_launch_log(&mut root, &label_owned, &month);
        if let serde_json::Value::Object(new_obj) = root {
            *obj = new_obj;
        }
        Ok(())
    });
}

pub(super) fn update_group_launch_log(root: &mut serde_json::Value, label: &str, month: &str) {
    if label.trim().is_empty() {
        return;
    }
    let Some(object) = root.as_object_mut() else {
        return;
    };
    let key = label.to_lowercase();
    let counts = object
        .entry("counts")
        .or_insert_with(|| serde_json::json!({}));
    if !counts.is_object() {
        *counts = serde_json::json!({});
    }
    if let Some(counts) = counts.as_object_mut() {
        let count = counts
            .get(&key)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        counts.insert(key, serde_json::json!(count + 1.0));
    }
    let months = object
        .entry("months")
        .or_insert_with(|| serde_json::json!({}));
    if !months.is_object() {
        *months = serde_json::json!({});
    }
    if let Some(months) = months.as_object_mut() {
        let count = months
            .get(month)
            .and_then(serde_json::Value::as_f64)
            .unwrap_or(0.0);
        months.insert(month.to_owned(), serde_json::json!(count + 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::local_year_month;

    #[test]
    fn local_year_month_formats_yyyy_mm() {
        let ym = local_year_month();
        let bytes = ym.as_bytes();
        assert_eq!(bytes.len(), 7);
        assert_eq!(bytes[4], b'-');
        assert!(bytes[..4].iter().all(|b| b.is_ascii_digit()));
        assert!(bytes[5..].iter().all(|b| b.is_ascii_digit()));
    }
}
