    use super::*;
    use super::library_history::update_group_launch_log;
    use super::library_wheel::{group_item_value, load_group_file};

    #[test]
    fn custom_radial_json_maps_csharp_fields_and_relative_paths() {
        let root = std::env::temp_dir().join(format!(
            "radiallauncher-custom-wheel-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("radial.json");
        std::fs::write(
            &file,
            r#"{
                "group":"Action & Combat",
                "center":"back",
                "items":[{
                    "label":"Sample Game",
                    "path":"bin\\sample.exe",
                    "args":"-windowed",
                    "workingDir":"bin",
                    "steamAppId":"1234",
                    "uniqueId":"Manual_Sample",
                    "date":"2020"
                }]
            }"#,
        )
        .unwrap();

        let wheel = load_group_file(&file).unwrap();
        let item = &wheel["items"][0];
        assert_eq!(wheel["name"], "Action & Combat");
        assert_eq!(wheel["center"], "back");
        assert_eq!(item["Name"], "Sample Game");
        assert_eq!(
            item["LaunchTarget"],
            root.join("bin")
                .join("sample.exe")
                .to_string_lossy()
                .as_ref()
        );
        assert_eq!(item["LaunchArgs"], "-windowed");
        assert_eq!(
            item["InstallDir"],
            root.join("bin").to_string_lossy().as_ref()
        );
        assert_eq!(item["SteamAppId"], "1234");
        assert_eq!(item["UniqueId"], "Manual_Sample");
        assert_eq!(item["Date"], "2020");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn radial_wheel_reference_without_path_is_retained_for_subwheel_navigation() {
        let item = serde_json::json!({ "label": "Action", "wheel": "Action & Combat" });
        let mapped = group_item_value(&item, Path::new("C:\\Game Groups\\Games")).unwrap();
        assert_eq!(mapped["Name"], "Action");
        assert_eq!(mapped["Wheel"], "Action & Combat");
        assert_eq!(mapped["LaunchTarget"], "");
    }

    #[test]
    fn franchise_children_keep_csharp_fields_and_resolve_relative_launch_paths() {
        let base = Path::new(r"C:\Game Groups\Action");
        let parent = serde_json::json!({
            "label": "Series Root",
            "path": "root.exe",
            "franchise": [{
                "label": "Series Entry",
                "path": "entries\\entry.exe",
                "args": "-safe",
                "workingDir": "entries",
                "icon": "entries\\cover.jpg",
                "date": "2020"
            }]
        });
        let mapped = group_item_value(&parent, base).unwrap();
        let child = &mapped["Franchise"][0];
        assert_eq!(child["Label"], "Series Entry");
        assert_eq!(
            child["LaunchTarget"],
            r"C:\Game Groups\Action\entries\entry.exe"
        );
        assert_eq!(child["LaunchArgs"], "-safe");
        assert_eq!(child["InstallDir"], r"C:\Game Groups\Action\entries");
        assert_eq!(
            child["IconPath"],
            r"C:\Game Groups\Action\entries\cover.jpg"
        );
        assert_eq!(child["Date"], "2020");
    }

    #[test]
    fn group_launch_log_preserves_and_increments_the_csharp_schema() {
        let mut log = serde_json::json!({
            "counts": { "game one": 2 },
            "months": { "2026-12": 4 },
            "other": "preserved"
        });
        update_group_launch_log(&mut log, "Game One", "2026-12");
        update_group_launch_log(&mut log, "Game Two", "2026-12");
        assert_eq!(log["counts"]["game one"], 3.0);
        assert_eq!(log["counts"]["game two"], 1.0);
        assert_eq!(log["months"]["2026-12"], 6.0);
        assert_eq!(log["other"], "preserved");
    }
