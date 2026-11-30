/// Pure demand gate for the ETW and ICMP worker.
#[derive(Debug, Default)]
pub(super) struct TelemetryDemand {
    session_active: bool,
    metrics_until_ms: Option<u64>,
}

impl TelemetryDemand {
    pub(super) fn set_session_active(&mut self, active: bool) {
        self.session_active = active;
    }

    pub(super) fn request_metrics(&mut self, now_ms: u64) {
        self.metrics_until_ms = Some(now_ms.saturating_add(60_000));
    }

    pub(super) fn should_run(&self, now_ms: u64) -> bool {
        self.session_active || self.metrics_until_ms.is_some_and(|until| now_ms < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_demand_does_not_start_telemetry() {
        assert!(!TelemetryDemand::default().should_run(0));
    }

    #[test]
    fn metrics_request_keeps_telemetry_active_for_sixty_seconds() {
        let mut demand = TelemetryDemand::default();
        demand.request_metrics(1_000);

        assert!(demand.should_run(1_000));
        assert!(demand.should_run(60_999));
        assert!(!demand.should_run(61_000));
    }

    #[test]
    fn active_session_keeps_telemetry_running_past_metrics_deadline() {
        let mut demand = TelemetryDemand::default();
        demand.request_metrics(0);
        demand.set_session_active(true);

        assert!(demand.should_run(60_000));
        demand.set_session_active(false);
        assert!(!demand.should_run(60_000));
    }

    #[test]
    fn a_later_metrics_request_extends_the_idle_deadline() {
        let mut demand = TelemetryDemand::default();
        demand.request_metrics(0);
        demand.request_metrics(30_000);

        assert!(demand.should_run(89_999));
        assert!(!demand.should_run(90_000));
    }
}
