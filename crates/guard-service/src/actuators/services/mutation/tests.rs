use super::{is_policy_only, is_windows_update_service, restore_step, RestoreStep};
    use windows::Win32::System::Services::{
        SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STOP_PENDING, SERVICE_STOPPED,
    };

    #[test]
    fn dosvc_is_marked_policy_only_before_any_scm_operation() {
        assert!(is_policy_only("DoSvc"));
        assert!(is_policy_only("dosvc"));
        assert!(!is_policy_only("BITS"));
    }

    #[test]
    fn only_windows_update_download_services_are_deferred_for_servicing() {
        assert!(is_windows_update_service("wuauserv"));
        assert!(is_windows_update_service("UsoSvc"));
        assert!(!is_windows_update_service("BITS"));
    }

    #[test]
    fn restore_wait_timeout_is_an_error_until_service_is_running() {
        assert_eq!(restore_step(SERVICE_RUNNING, true, true), RestoreStep::Done);
        assert_eq!(restore_step(SERVICE_STOPPED, false, false), RestoreStep::Start);
        assert_eq!(
            restore_step(SERVICE_STOP_PENDING, true, true),
            RestoreStep::Failed(SERVICE_STOP_PENDING)
        );
        assert_eq!(
            restore_step(SERVICE_START_PENDING, true, true),
            RestoreStep::Failed(SERVICE_START_PENDING)
        );
    }
