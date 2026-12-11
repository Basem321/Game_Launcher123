//! Central rodio worker: one-shot queue plus named seamless loops whose
//! effective volume is recomputed from live mix state every tick. Fades are
//! wall-clock based (`Instant`), never iteration-count based, and a fading
//! loop reports completion through its `done` channel exactly once.

use rodio::{Decoder, OutputStream, Sink, Source};
use std::collections::HashMap;
use std::io::{BufReader, Cursor};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(crate) const FADE_MS: u64 = 190;

/// BUG-094: hard caps so a misbehaving frontend cannot grow loops/sinks.
const MAX_ACTIVE_LOOPS: usize = 16;
const MAX_ACTIVE_SINKS: usize = 32;

pub(crate) type DoneSender = mpsc::SyncSender<()>;

pub(crate) enum AudioMessage {
    Play {
        data: Vec<u8>,
        volume: f32,
    },
    StartLoop {
        id: String,
        data: Vec<u8>,
        category: usize,
    },
    StopLoop {
        id: String,
        fade_ms: u32,
        done: Option<DoneSender>,
    },
    SetLoopSpeed {
        id: String,
        speed: f32,
    },
    UpdateMix {
        mix: MixState,
    },
}

/// Live mix applied to every sink. `base` volumes stay 1.0 in the worker;
/// audibility is purely a function of this state, master, category, and any
/// active fade multiplier — so muting silences running loops immediately
/// without destroying them, and unmuting never restarts an ended loop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MixState {
    pub audible: bool,
    pub master: f32,
    pub categories: [f32; 4],
}

impl Default for MixState {
    fn default() -> Self {
        Self {
            audible: true,
            master: 1.0,
            categories: [1.0; 4],
        }
    }
}

/// Linear fade multiplier at `elapsed` of `duration` (1.0 → 0.0).
pub(crate) fn fade_multiplier(elapsed: Duration, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 0.0;
    }
    let ratio = elapsed.as_secs_f32() / duration.as_secs_f32();
    (1.0 - ratio).clamp(0.0, 1.0)
}

pub(crate) fn effective_volume(base: f32, mix: &MixState, category: usize, fade: f32) -> f32 {
    if !mix.audible {
        return 0.0;
    }
    (base * mix.master * mix.categories[category.min(3)] * fade).clamp(0.0, 1.0)
}

struct LoopState {
    sink: Sink,
    category: usize,
}

struct FadeState {
    started: Instant,
    duration: Duration,
    done: Option<DoneSender>,
}

pub(crate) fn spawn_worker(
    receiver: mpsc::Receiver<AudioMessage>,
    ready_sender: mpsc::SyncSender<bool>,
    initial_mix: MixState,
) {
    let error_sender = ready_sender.clone();
    let worker = std::thread::Builder::new()
        .name("radial-audio".to_owned())
        .spawn(move || {
            let Ok((_stream, handle)) = OutputStream::try_default() else {
                let _ = ready_sender.send(false);
                return;
            };
            let _ = ready_sender.send(true);
            let mut mix = initial_mix;
            let mut active_sinks: Vec<Sink> = Vec::new();
            let mut loops: HashMap<String, LoopState> = HashMap::new();
            let mut fading: HashMap<String, FadeState> = HashMap::new();
            loop {
                let mut completed: Vec<DoneSender> = Vec::new();
                let mut finished_ids: Vec<String> = Vec::new();
                match receiver.recv_timeout(Duration::from_millis(20)) {
                    Ok(AudioMessage::Play { data, volume }) => {
                        if mix.audible && active_sinks.len() < MAX_ACTIVE_SINKS {
                            match Sink::try_new(&handle) {
                                Ok(sink) => match Decoder::new(BufReader::new(Cursor::new(data))) {
                                    Ok(source) => {
                                        sink.set_volume(volume);
                                        sink.append(source);
                                        active_sinks.push(sink);
                                    }
                                    Err(error) => {
                                        eprintln!("radial-audio: sound decode failed: {error}")
                                    }
                                },
                                Err(error) => {
                                    eprintln!("radial-audio: output sink unavailable: {error}")
                                }
                            }
                        }
                    }
                    Ok(AudioMessage::StartLoop { id, data, category }) => {
                        // Exactly one instance per id: replacing completes any
                        // pending fade waiter so callers never hang.
                        if let Some(old_fade) = fading.remove(&id) {
                            if let Some(done) = old_fade.done {
                                completed.push(done);
                            }
                        }
                        let replacing = loops.contains_key(&id);
                        loops.remove(&id);
                        if replacing || loops.len() < MAX_ACTIVE_LOOPS {
                            match Sink::try_new(&handle) {
                                Ok(sink) => match Decoder::new(BufReader::new(Cursor::new(data))) {
                                    Ok(source) => {
                                        sink.set_volume(effective_volume(1.0, &mix, category, 1.0));
                                        sink.append(source.repeat_infinite());
                                        loops.insert(id, LoopState { sink, category });
                                    }
                                    Err(error) => {
                                        eprintln!("radial-audio: loop decode failed: {error}")
                                    }
                                },
                                Err(error) => {
                                    eprintln!("radial-audio: loop sink unavailable: {error}")
                                }
                            }
                        }
                    }
                    Ok(AudioMessage::StopLoop { id, fade_ms, done }) => {
                        if fade_ms == 0 || !loops.contains_key(&id) {
                            loops.remove(&id);
                            fading.remove(&id);
                            if let Some(done) = done {
                                completed.push(done);
                            }
                        } else if let Some(existing) = fading.get_mut(&id) {
                            // Already fading: keep the original start time so
                            // duration stays honest. BUG-095: complete the
                            // superseded waiter instead of dropping it
                            // (its awaiter timed out spuriously + double-stop).
                            if done.is_some() {
                                if let Some(old) = existing.done.take() {
                                    completed.push(old);
                                }
                                existing.done = done;
                            }
                        } else {
                            fading.insert(
                                id,
                                FadeState {
                                    started: Instant::now(),
                                    duration: Duration::from_millis(u64::from(fade_ms)),
                                    done,
                                },
                            );
                        }
                    }
                    Ok(AudioMessage::SetLoopSpeed { id, speed }) => {
                        if let Some(state) = loops.get(&id) {
                            state.sink.set_speed(speed);
                        }
                    }
                    Ok(AudioMessage::UpdateMix { mix: new_mix }) => {
                        mix = new_mix;
                        if !mix.audible {
                            // Silence already-playing one-shots right away;
                            // loops stay alive at volume 0 (see module docs).
                            active_sinks.clear();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                // Time-based fade progression + live mix application. This
                // runs every iteration, but the multiplier derives from the
                // monotonic clock, not from how often we iterate.
                let now = Instant::now();
                for (id, state) in loops.iter() {
                    let fade = match fading.get(id) {
                        Some(fade) => {
                            fade_multiplier(now.duration_since(fade.started), fade.duration)
                        }
                        None => 1.0,
                    };
                    state
                        .sink
                        .set_volume(effective_volume(1.0, &mix, state.category, fade));
                }
                for (id, fade) in fading.iter() {
                    if now.duration_since(fade.started) >= fade.duration {
                        finished_ids.push(id.clone());
                    }
                }
                for id in finished_ids {
                    loops.remove(&id);
                    if let Some(fade) = fading.remove(&id) {
                        if let Some(done) = fade.done {
                            completed.push(done);
                        }
                    }
                }
                for done in completed {
                    let _ = done.send(());
                }
                active_sinks.retain(|sink| !sink.empty());
            }
        });
    // The caller wires ready_receiver; surface spawn failure there.
    match worker {
        Ok(_) => {}
        Err(error) => {
            eprintln!("radial-audio: worker could not start: {error}");
            let _ = error_sender.send(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_multiplier_is_time_based_and_bounded() {
        let duration = Duration::from_millis(FADE_MS);
        assert_eq!(fade_multiplier(Duration::ZERO, duration), 1.0);
        let half = fade_multiplier(Duration::from_millis(95), duration);
        assert!(
            (half - 0.5).abs() < 0.02,
            "half-way fade must be ~0.5, got {half}"
        );
        assert_eq!(fade_multiplier(duration, duration), 0.0);
        assert_eq!(fade_multiplier(duration * 3, duration), 0.0);
        assert_eq!(
            fade_multiplier(Duration::from_millis(10), Duration::ZERO),
            0.0
        );
    }

    #[test]
    fn effective_volume_respects_mute_master_category_and_fade() {
        let mix = MixState {
            audible: true,
            master: 0.5,
            categories: [1.0, 0.6, 0.4, 0.8],
        };
        assert!((effective_volume(1.0, &mix, 0, 1.0) - 0.5).abs() < 0.001);
        assert!((effective_volume(1.0, &mix, 1, 1.0) - 0.3).abs() < 0.001);
        assert!((effective_volume(1.0, &mix, 2, 0.5) - 0.1).abs() < 0.001);
        // Muted or zero master/category silences only via the product.
        let muted = MixState {
            audible: false,
            ..mix
        };
        assert_eq!(effective_volume(1.0, &muted, 0, 1.0), 0.0);
        let zero_master = MixState { master: 0.0, ..mix };
        assert_eq!(effective_volume(1.0, &zero_master, 0, 1.0), 0.0);
        let mut zero_category = mix;
        zero_category.categories[3] = 0.0;
        assert_eq!(effective_volume(1.0, &zero_category, 3, 1.0), 0.0);
        assert!(effective_volume(1.0, &zero_category, 0, 1.0) > 0.0);
        // Out-of-range category indexes clamp to the last slot.
        assert_eq!(
            effective_volume(1.0, &mix, 99, 1.0),
            effective_volume(1.0, &mix, 3, 1.0)
        );
    }
}
