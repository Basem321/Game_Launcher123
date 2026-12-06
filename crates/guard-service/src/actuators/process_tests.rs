    use super::*;

    #[test]
    fn find_game_pid_normalizes_names_and_prefers_the_newest_instance() {
        let procs = vec![
            ProcEntry { pid: 100, parent_pid: 1, exe: "Game.exe".into() },
            ProcEntry { pid: 200, parent_pid: 1, exe: "game.exe".into() },
            ProcEntry { pid: 300, parent_pid: 1, exe: "other.exe".into() },
        ];
        assert_eq!(find_game_pid("GAME.EXE", &procs), Some(200));
        assert_eq!(find_game_pid("missing.exe", &procs), None);
    }

    #[test]
    fn suspend_paths_accept_only_vendor_layouts() {
        assert!(is_expected_suspend_path(
            "OneDrive.exe",
            r"C:\Users\me\AppData\Local\Microsoft\OneDrive\OneDrive.exe"
        ));
        assert!(is_expected_suspend_path(
            "Dropbox.exe",
            r"C:\Program Files (x86)\Dropbox\Client\Dropbox.exe"
        ));
        assert!(is_expected_suspend_path(
            "GoogleDriveFS.exe",
            r"C:\Program Files\Google\Drive File Stream\105.0\GoogleDriveFS.exe"
        ));
        assert!(is_expected_suspend_path(
            "MicrosoftEdgeUpdate.exe",
            r"C:\Program Files (x86)\Microsoft\EdgeUpdate\MicrosoftEdgeUpdate.exe"
        ));
        assert!(is_expected_suspend_path(
            "AdobeUpdateService.exe",
            r"C:\Program Files (x86)\Common Files\Adobe\AdobeUpdateService.exe"
        ));
    }

    #[test]
    fn suspend_paths_reject_lookalikes_and_unknown_executables() {
        // Same file name from an unrelated folder must not be suspended.
        assert!(!is_expected_suspend_path(
            "Dropbox.exe",
            r"C:\Games\Dropbox.exe"
        ));
        assert!(!is_expected_suspend_path(
            "OneDrive.exe",
            r"C:\Temp\OneDrive\OneDrive.exe"
        ));
        assert!(!is_expected_suspend_path(
            "GoogleDriveFS.exe",
            r"C:\Program Files\Google\Chrome\GoogleDriveFS.exe"
        ));
        // Executables outside the allowlisted suspend set are always rejected.
        assert!(!is_expected_suspend_path(
            "explorer.exe",
            r"C:\Windows\explorer.exe"
        ));
    }

    #[test]
    fn only_missing_pid_is_treated_as_already_gone() {
        let gone = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
            ERROR_INVALID_PARAMETER.0,
        ));
        assert!(is_gone_process_error(&gone));

        let denied = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
            windows::Win32::Foundation::ERROR_ACCESS_DENIED.0,
        ));
        assert!(!is_gone_process_error(&denied));
    }
