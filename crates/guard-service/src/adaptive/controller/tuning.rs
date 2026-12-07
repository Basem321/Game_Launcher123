//! Measurement-gated tuning commands emitted once per session.

use super::{ActiveAction, AdaptiveCommand, AdaptiveController};
use crate::adaptive::constants::{CORE_PARKING_AC_VALUE, DSCP_GAME};
use crate::adaptive::signals::SessionSignals;
use crate::adaptive::tuning::{self, TuningCandidate};

impl AdaptiveController {
    pub(super) fn maybe_gate_tunings(&mut self, signals: &SessionSignals) -> Vec<AdaptiveCommand> {
        if self.tunings_emitted {
            return Vec::new();
        }
        self.tunings_emitted = true;
        let mut out = Vec::new();
        if tuning::allowed(&self.gate, TuningCandidate::DscpGame) {
            if let Some(game) = &signals.game_exe {
                let id = String::from("adaptive-tuning-dscp-game");
                out.push(AdaptiveCommand::Dscp {
                    action_id: id.clone(),
                    exe: game.clone(),
                    dscp: DSCP_GAME,
                    identity: None,
                });
                self.push_tuning_action(id, game, "dscp", "gated DSCP 46 for game packets");
                self.report
                    .tunings
                    .push(TuningCandidate::DscpGame.label().into());
            }
        }
        if tuning::allowed(&self.gate, TuningCandidate::TcpAck) {
            if let Some(interface) = &signals.active_interface {
                let id = String::from("adaptive-tuning-tcp-ack");
                out.push(AdaptiveCommand::TuningTcpAck {
                    action_id: id.clone(),
                    interface: interface.clone(),
                    value: 1,
                });
                self.push_tuning_action(id, interface, "tcp_ack", "gated TcpAckFrequency=1");
                self.report
                    .tunings
                    .push(TuningCandidate::TcpAck.label().into());
            }
        }
        if tuning::allowed(&self.gate, TuningCandidate::CoreParking) && signals.on_ac_power {
            let id = String::from("adaptive-tuning-core-parking");
            out.push(AdaptiveCommand::TuningCoreParking {
                action_id: id.clone(),
                value: CORE_PARKING_AC_VALUE,
            });
            self.push_tuning_action(id, "powercfg", "core_parking", "gated AC core parking");
            self.report
                .tunings
                .push(TuningCandidate::CoreParking.label().into());
        }
        out
    }

    fn push_tuning_action(&mut self, id: String, exe: &str, kind: &'static str, reason: &str) {
        self.actions.push(ActiveAction {
            id,
            exe: exe.into(),
            path: String::new(),
            kind,
            experiment_id: None,
            ping_before: None,
            ping_after: None,
            bytes_bps: 0,
            reason: reason.into(),
            applied: false,
        });
    }
}
