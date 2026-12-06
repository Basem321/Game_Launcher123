    use super::*;
    use std::collections::HashSet;

    fn process(path: &str, parent_pid: u32) -> ProcessInfo {
        ProcessInfo {
            image_path: path.into(),
            exe_name: path.rsplit(['\\', '/']).next().unwrap_or(path).into(),
            parent_pid,
            start_time: 1,
        }
    }

    #[test]
    fn stop_event_without_correlated_start_clears_the_pid_entry() {
        let mut processes = HashMap::from([(4242, process(r"C:\Games\Example\example.exe", 1))]);
        update_processes(
            &mut processes,
            &GuardEvent::ProcessStopped {
                pid: 4242,
                start_time: 0,
            },
        );
        assert!(!processes.contains_key(&4242));
    }

    #[test]
    fn discovered_library_game_requires_second_signal_by_default() {
        let processes = HashMap::from([(10, process(r"C:\Games\Example\example.exe", 1))]);
        let known = KnownGames {
            exe_names: HashSet::from([String::from("example")]),
            ..Default::default()
        };
        assert_eq!(best_candidate(&processes, &known, None), None);
        assert_eq!(
            best_candidate(&processes, &known, Some((10, true))),
            Some((10, String::from("example.exe")))
        );

        let single_signal = KnownGames {
            activation_threshold: 3,
            ..known
        };
        assert_eq!(
            best_candidate(&processes, &single_signal, None),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn unrelated_vgc_does_not_activate_a_fullscreen_non_game_exe() {
        let processes = HashMap::from([
            (10, process(r"C:\Tools\Editor\editor.exe", 1)),
            (
                20,
                process(r"C:\Program Files\Riot Vanguard\vgc.exe", 1),
            ),
        ]);
        assert_eq!(
            best_candidate(&processes, &KnownGames::default(), Some((10, true))),
            None
        );
    }

    #[test]
    fn anti_cheat_in_the_same_folder_binds_to_the_candidate() {
        let processes = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 1)),
            (
                20,
                process(r"C:\Games\Example\EasyAntiCheat_EOS.exe", 10),
            ),
        ]);
        assert_eq!(
            best_candidate(&processes, &KnownGames::default(), Some((10, true))),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn anti_cheat_parent_or_child_binds_through_the_process_tree() {
        let parent_anti_cheat = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 20)),
            (
                20,
                process(r"C:\Program Files\EasyAntiCheat\EasyAntiCheat.exe", 1),
            ),
        ]);
        assert_eq!(
            best_candidate(
                &parent_anti_cheat,
                &KnownGames::default(),
                Some((10, true))
            ),
            Some((10, String::from("example.exe")))
        );

        let child_anti_cheat = HashMap::from([
            (10, process(r"C:\Games\Example\example.exe", 1)),
            (
                20,
                process(r"C:\Program Files\EasyAntiCheat\EasyAntiCheat.exe", 10),
            ),
        ]);
        assert_eq!(
            best_candidate(
                &child_anti_cheat,
                &KnownGames::default(),
                Some((10, true))
            ),
            Some((10, String::from("example.exe")))
        );
    }

    #[test]
    fn graphics_module_names_match_case_insensitively() {
        assert!(is_graphics_module("d3d11.dll"));
        assert!(is_graphics_module("D3D12.DLL"));
        assert!(is_graphics_module("vulkan-1.dll"));
        assert!(!is_graphics_module("opengl32.dll"));
        assert!(!graphics_dll_loaded(u32::MAX));
    }
