use super::*;
use std::sync::Arc as StdArc;
use std::thread;

fn test_path(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui/json-store")
        .join(format!("{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.join("settings.json")
}

#[test]
fn concurrent_updates_do_not_lose_writes() {
    let path = test_path("concurrent");
    let mut handles = Vec::new();
    for i in 0..8 {
        let p = path.clone();
        handles.push(thread::spawn(move || {
            update_json_object(&p, |obj| {
                let count = obj.get("counter").and_then(Value::as_i64).unwrap_or(0);
                obj.insert("counter".into(), serde_json::json!(count + 1));
                obj.insert(format!("key{i}"), serde_json::json!(i));
                Ok(())
            })
            .unwrap();
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    let raw = fs::read_to_string(&path).unwrap();
    let value: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["counter"], serde_json::json!(8), "{raw}");
    for i in 0..8 {
        assert_eq!(value[format!("key{i}")], serde_json::json!(i));
    }
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn corrupt_file_is_preserved_and_never_overwritten() {
    let path = test_path("corrupt");
    fs::write(&path, b"{ truncated json").unwrap();
    let err = update_json_object(&path, |obj| {
        obj.insert("x".into(), serde_json::json!(1));
        Ok(())
    })
    .unwrap_err();
    assert!(err.contains("corrupt"), "{err}");
    assert_eq!(fs::read(&path).unwrap(), b"{ truncated json");
    let dir = path.parent().unwrap();
    let archives: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".corrupt-"))
        .collect();
    assert_eq!(archives.len(), 1, "{archives:?}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn mutation_error_writes_nothing_and_unknown_fields_survive() {
    let path = test_path("mutate-err");
    fs::write(&path, br#"{"keep": 1}"#).unwrap();
    let err = update_json_object(&path, |obj| {
        obj.insert("new".into(), serde_json::json!(2));
        Err("abort this update".to_string())
    })
    .unwrap_err();
    assert_eq!(err, "abort this update");
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"keep": 1}"#);
    update_json_object(&path, |obj| {
        obj.insert("new".into(), serde_json::json!(2));
        Ok(())
    })
    .unwrap();
    let value: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(value["keep"], serde_json::json!(1));
    assert_eq!(value["new"], serde_json::json!(2));
    let _ = StdArc::new(());
    let _ = fs::remove_dir_all(path.parent().unwrap());
}
