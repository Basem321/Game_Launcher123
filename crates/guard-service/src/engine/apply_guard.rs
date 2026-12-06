#[derive(Debug, PartialEq, Eq)]
pub(super) enum ApplyFailure {
    Restored(String),
    RestorePending { apply: String, restore: String },
}

/// Immediately undoes an actuator that reports a failure after it may have
/// partially changed system state. A failed undo remains journaled for retry.
pub(super) fn apply_with_immediate_rollback(
    apply: impl FnOnce() -> Result<(), String>,
    rollback: impl FnOnce() -> Result<(), String>,
) -> Result<(), ApplyFailure> {
    match apply() {
        Ok(()) => Ok(()),
        Err(apply_error) => match rollback() {
            Ok(()) => Err(ApplyFailure::Restored(apply_error)),
            Err(restore_error) => Err(ApplyFailure::RestorePending {
                apply: apply_error,
                restore: restore_error,
            }),
        },
    }
}
