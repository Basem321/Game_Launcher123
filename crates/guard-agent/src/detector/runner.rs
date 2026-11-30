use super::events;
use super::foreground;
use super::scoring::{best_candidate, foreground_state, update_processes, ProcessInfo};
use super::AgentStatus;
use crate::library::KnownGames;
use crate::pipe_client::send_request;
use crate::scorer::{DebounceAction, GameDebounce};
use radial_ipc::{GuardEventEnvelope, Request, Response};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

pub(super) enum DetectorSignal {
    Process(GuardEventEnvelope),
    ForegroundChanged,
    Stop,
}

pub struct DetectorTask {
    handle: JoinHandle<()>,
    sender: Sender<DetectorSignal>,
}

impl DetectorTask {
    pub fn stop(self) {
        let _ = self.sender.send(DetectorSignal::Stop);
        let _ = self.handle.join();
    }
}

pub(super) fn spawn(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
) -> DetectorTask {
    let (sender, receiver) = mpsc::channel();
    let subscriber = events::spawn_subscriber(Arc::clone(&stop), sender.clone());
    let (foreground_thread, foreground_handle) = foreground::spawn(sender.clone());
    let handle = thread::spawn(move || {
        let _subscriber = subscriber;
        run_loop(stop, status, profile, receiver, foreground_thread, foreground_handle);
    });
    DetectorTask { handle, sender }
}

fn run_loop(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
    receiver: Receiver<DetectorSignal>,
    foreground_thread: u32,
    foreground_handle: JoinHandle<()>,
) {
    let mut processes = HashMap::<u32, ProcessInfo>::new();
    let mut debounce = GameDebounce::new();
    while !stop.load(Ordering::Relaxed) {
        let message = match debounce.next_deadline() {
            Some(deadline) => receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let now = Instant::now();
        match message {
            Ok(DetectorSignal::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(DetectorSignal::Process(envelope)) if envelope.v == radial_ipc::PROTOCOL_VERSION => {
                apply_action(debounce.advance(now), &mut debounce, &status, &profile);
                update_processes(&mut processes, &envelope.event);
                let known = KnownGames::load_default();
                let candidate = best_candidate(&processes, &known, foreground_state());
                debounce.observe(candidate, now);
                apply_action(debounce.advance(now), &mut debounce, &status, &profile);
            }
            Ok(DetectorSignal::ForegroundChanged) => {
                apply_action(debounce.advance(now), &mut debounce, &status, &profile);
                let known = KnownGames::load_default();
                let candidate = best_candidate(&processes, &known, foreground_state());
                debounce.observe(candidate, now);
                apply_action(debounce.advance(now), &mut debounce, &status, &profile);
            }
            Ok(DetectorSignal::Process(_)) => {}
            Err(RecvTimeoutError::Timeout) => {
                apply_action(debounce.advance(now), &mut debounce, &status, &profile);
            }
        }
    }
    foreground::stop(foreground_thread, foreground_handle);
}

fn apply_action(
    action: DebounceAction,
    debounce: &mut GameDebounce,
    status: &Arc<Mutex<AgentStatus>>,
    profile: &str,
) {
    match action {
        DebounceAction::None => {}
        DebounceAction::Activate { exe, .. } => match send_request(Request::GameStarted {
            exe_hint: exe.clone(),
            profile: profile.to_owned(),
        }) {
            Ok(Response::Ack { message }) => {
                let mut state = status.lock().unwrap();
                state.active = true;
                state.game_exe = Some(exe);
                state.profile = profile.to_owned();
                state.last_note = Some(message);
                drop(state);
                refresh_service_state(status);
            }
            Ok(Response::Error { msg, .. }) | Err(msg) => {
                status.lock().unwrap().last_note = Some(format!("Activate failed: {msg}"));
                debounce.force_reset();
                refresh_service_state(status);
            }
            _ => {}
        },
        DebounceAction::Deactivate { .. } => match send_request(Request::Off) {
            Ok(Response::Ack { message }) => {
                let mut state = status.lock().unwrap();
                state.active = false;
                state.game_exe = None;
                state.last_note = Some(message);
                drop(state);
                refresh_service_state(status);
            }
            Ok(Response::Error { msg, .. }) | Err(msg) => {
                status.lock().unwrap().last_note = Some(format!("Deactivate failed: {msg}"));
                refresh_service_state(status);
            }
            _ => {}
        },
    }
}

fn refresh_service_state(status: &Arc<Mutex<AgentStatus>>) {
    if let Ok(Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        ..
    }) = send_request(Request::Status)
    {
        if let Ok(mut state) = status.lock() {
            state.active = active;
            state.rollback_pending = rollback_pending;
            state.game_exe = game_exe;
            if let Some(profile) = profile {
                state.profile = profile;
            }
            state.last_note = rollback_pending.then(|| "Rollback pending; run guard-cli recover".into());
        }
    }
}
