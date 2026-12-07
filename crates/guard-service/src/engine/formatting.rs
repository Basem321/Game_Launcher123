use super::*;

pub(super) fn summarize_change(c: &JournalChange) -> String {
    match c {
        JournalChange::Service {
            name,
            original_start,
            was_running,
        } => {
            format!("service:{name} (orig={original_start:?}, was_running={was_running})")
        }
        JournalChange::Registry {
            value, original, ..
        } => format!("reg:{value} (orig={original:?})"),
        JournalChange::ProcessSuspended { pid, exe, .. } => format!("suspend:{exe} (pid={pid})"),
        JournalChange::QosPolicy { name, .. } => format!("qos:{name}"),
        JournalChange::TuningRegistry { value, .. } => format!("tuning-reg:{value}"),
        JournalChange::CoreParking { original, .. } => {
            format!("core-parking (orig={original:?})")
        }
    }
}

pub(super) fn summarize_action(a: &PlannedAction) -> String {
    match a {
        PlannedAction::DisableService { name } => format!("service:{name}"),
        PlannedAction::SetRegistryDword { value, desired, .. } => format!("reg:{value}={desired}"),
        PlannedAction::SuspendApp { exe } => format!("suspend:{exe}"),
        PlannedAction::ThrottleApp { exe, kbps, .. } => format!("throttle:{exe} ({kbps} kbps)"),
    }
}
