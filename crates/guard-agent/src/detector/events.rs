use radial_ipc::{read_frame, write_frame, GuardEvent, GuardEventEnvelope, EVENTS_PIPE_NAME, PROTOCOL_VERSION};
use std::fs::OpenOptions;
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
            let Ok(mut pipe) = OpenOptions::new().read(true).write(true).open(EVENTS_PIPE_NAME) else {
                thread::sleep(Duration::from_millis(500));
                continue;
            };
            if write_frame(&mut pipe, &GuardEventEnvelope::new(GuardEvent::Subscribe)).is_err() {
                continue;
            }
            loop {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                match read_frame::<_, GuardEventEnvelope>(&mut pipe) {
                    Ok(message) if message.v == PROTOCOL_VERSION => match message.event {
                        GuardEvent::ProcessStarted { .. } | GuardEvent::ProcessStopped { .. } => {
                            if sender.send(DetectorSignal::Process(message)).is_err() {
                                return;
                            }
                        }
                        GuardEvent::Subscribe => {}
                    },
                    _ => break,
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
    })
}
