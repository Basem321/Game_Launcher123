    use super::{apply_with_immediate_rollback, ApplyFailure};
    use std::cell::Cell;

    #[test]
    fn failed_actuation_runs_immediate_rollback() {
        let restored = Cell::new(false);
        let result = apply_with_immediate_rollback(
            || Err("injected partial failure".into()),
            || {
                restored.set(true);
                Ok(())
            },
        );

        assert_eq!(result, Err(ApplyFailure::Restored("injected partial failure".into())));
        assert!(restored.get());
    }

    #[test]
    fn failed_immediate_rollback_is_reported_as_retryable() {
        let result = apply_with_immediate_rollback(
            || Err("actuation failed".into()),
            || Err("restore failed".into()),
        );

        assert_eq!(
            result,
            Err(ApplyFailure::RestorePending {
                apply: "actuation failed".into(),
                restore: "restore failed".into(),
            })
        );
    }
