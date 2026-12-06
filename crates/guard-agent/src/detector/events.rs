use crate::library::is_game_guard_enabled;
use radial_ipc::pipe_server::open_pipe_client;
use radial_ipc::{
    read_frame, write_frame, GuardEvent, GuardEventEnvelope, EVENTS_PIPE_NAME, PROTOCOL_VERSION,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::runner::DetectorSignal;

pub(super) fn spawn_subscriber(
    stop: Arc<AtomicBool>,
    sender: Sender<DetectorSignal>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if !is_game_guard_enabled() {
                thread::sleep(Duration::from_millis(1000));
                continue;
            }
            let Ok(mut pipe) = open_pipe_client(EVENTS_PIPE_NAME) else {
                thread::sleep(Duration::from_millis(500));
                continue;
            };
            if write_frame(&mut pipe, &GuardEventEnvelope::new(GuardEvent::Subscribe)).is_err() {
                continue;
            }
            loop {
                if stop.load(Ordering::Relaxed) || !is_game_guard_enabled() {
                    return;
                }
                match read_frame::<_, GuardEventEnvelope>(&mut pipe) {
                    Ok(message) if message.v == PROTOCOL_VERSION => {
                        if is_process_lifecycle_event(&message.event)
                            && sender.send(DetectorSignal::Process(message)).is_err()
                        {
                            return;
                        }
                    }
                    _ => break,
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
    })
}

fn is_process_lifecycle_event(event: &GuardEvent) -> bool {
    matches!(
        event,
        GuardEvent::ProcessStarted { .. } | GuardEvent::ProcessStopped { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::is_process_lifecycle_event;
    use radial_ipc::GuardEvent;

    #[test]
    fn subscriber_forwards_only_lifecycle_events() {
        let started = GuardEvent::ProcessStarted {
            pid: 42,
            parent_pid: 1,
            image_path: String::new(),
            exe_name: String::new(),
            start_time: 1,
        };
        let stopped = GuardEvent::ProcessStopped {
            pid: 42,
            start_time: 1,
        };

        assert!(is_process_lifecycle_event(&started));
        assert!(is_process_lifecycle_event(&stopped));
        assert!(!is_process_lifecycle_event(&GuardEvent::Subscribe));
    }
}
