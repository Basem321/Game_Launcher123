//! Audio worker queue initialization (BUG-096): bounded ready wait
//! with timed retry of transient device failures.

use super::audio_worker::AudioMessage;
use super::{effective_audio, mix_from, AudioSender};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

type QueueEntry = (Result<AudioSender, String>, Instant);
static AUDIO_QUEUE: OnceLock<Mutex<Option<QueueEntry>>> = OnceLock::new();
const AUDIO_INIT_TIMEOUT: Duration = Duration::from_secs(5);
const AUDIO_FAILURE_RETRY: Duration = Duration::from_secs(30);

pub(super) fn audio_sender() -> Result<AudioSender, String> {
    let cell = AUDIO_QUEUE.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((cached, failed_at)) = guard.as_ref() {
        match cached {
            Ok(sender) => return Ok(sender.clone()),
            Err(message) => {
                if failed_at.elapsed() < AUDIO_FAILURE_RETRY {
                    return Err(message.clone());
                }
                // fall through: retry initialization
            }
        }
    }
    let (sender, receiver) = mpsc::channel::<AudioMessage>();
    let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
    let initial_mix = mix_from(&effective_audio());
    super::audio_worker::spawn_worker(receiver, ready_sender, initial_mix);
    let result = match ready_receiver.recv_timeout(AUDIO_INIT_TIMEOUT) {
        Ok(true) => Ok(sender),
        Ok(false) => Err("audio output device is unavailable".to_owned()),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            Err("audio worker initialization timed out".to_owned())
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err("audio worker failed to initialize".to_owned())
        }
    };
    let stored = result.clone();
    *guard = Some((result, std::time::Instant::now()));
    stored
}
