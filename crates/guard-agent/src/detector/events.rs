use crate::library::is_game_guard_enabled;
use radial_ipc::pipe_server::open_pipe_client;
use radial_ipc::{
    read_frame, write_frame, GuardEvent, GuardEventEnvelope, EVENTS_PIPE_NAME, PROTOCOL_VERSION,
};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

use super::runner::DetectorSignal;

pub(super) fn spawn_subscriber(
    stop: Arc<AtomicBool>,
    sender: Sender<DetectorSignal>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            // BUG-024: disabling Guard pauses (sleep-poll) instead of
            // killing this thread; re-enabling reconnects below.
            if !is_game_guard_enabled() {
                thread::sleep(Duration::from_millis(1000));
                continue;
            }
            let Ok(mut pipe) = open_pipe_client(EVENTS_PIPE_NAME) else {
                thread::sleep(Duration::from_millis(500));
                continue;
            };
            if write_frame(&mut pipe, &GuardEventEnvelope::new(GuardEvent::Subscribe)).is_err() {
                // BUG-025: back off instead of spinning on write failure.
                thread::sleep(Duration::from_millis(250));
                continue;
            }
            // Fresh subscription: the runner must drop any stale process
            // map entries accumulated before a disconnect/disable gap.
            if sender.send(DetectorSignal::ResetProcesses).is_err() {
                return;
            }
            // BUG-025: poll with PeekNamedPipe so stop/disable are
            // observed within ~100ms instead of blocking forever in a
            // synchronous read.
            let mut broken = false;
            while !stop.load(Ordering::Relaxed) && is_game_guard_enabled() {
                match peek_available(&pipe) {
                    Ok(0) => {
                        thread::sleep(Duration::from_millis(100));
                        continue;
                    }
                    Ok(_) => {}
                    Err(()) => {
                        broken = true;
                        break;
                    }
                }
                match read_frame::<_, GuardEventEnvelope>(&mut pipe) {
                    Ok(message) if message.v == PROTOCOL_VERSION => {
                        if is_process_lifecycle_event(&message.event)
                            && sender.send(DetectorSignal::Process(message)).is_err()
                        {
                            return;
                        }
                    }
                    _ => {
                        broken = true;
                        break;
                    }
                }
            }
            let _ = broken;
            if stop.load(Ordering::Relaxed) {
                return;
            }
            thread::sleep(Duration::from_millis(250));
        }
    })
}

fn peek_available(pipe: &std::fs::File) -> Result<u32, ()> {
    let mut available: u32 = 0;
    unsafe {
        PeekNamedPipe(
            HANDLE(pipe.as_raw_handle()),
            None,
            0,
            None,
            Some(&mut available),
            None,
        )
    }
    .map_err(|_| ())?;
    Ok(available)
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
