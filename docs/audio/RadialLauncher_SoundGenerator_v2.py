#!/usr/bin/env python3
"""Radial Launcher procedural sound generator (v2).

Generates 46 original WAV sound effects using synthesized oscillators, filtered
noise, envelopes and small mechanical/electronic layers. No third-party audio
samples are used.

Dependency: numpy
Install:    python -m pip install numpy
Run:        python RadialLauncher_SoundGenerator_v2.py

Output: RadialLauncher_SoundPack_v2/
Format: 48 kHz, 16-bit PCM WAV. Most assets are mono; rotational/startup
ambiences are stereo. Loop assets are rendered without destructive fade-outs.
"""
from __future__ import annotations

import math
import os
import wave
import struct
from pathlib import Path
from typing import Iterable

try:
    import numpy as np
except ImportError as exc:  # pragma: no cover - clear end-user diagnostic
    raise SystemExit(
        "This generator requires NumPy. Install it with: python -m pip install numpy"
    ) from exc

SR = 48_000
ROOT_DIR = Path(__file__).resolve().parent / "RadialLauncher_SoundPack_v2"
SEED = 3212026
RNG = np.random.default_rng(SEED)
PEAK_LIMIT = 10 ** (-2.0 / 20.0)  # -2 dBFS safety ceiling


def seconds(duration: float) -> np.ndarray:
    return np.arange(max(1, int(round(SR * duration))), dtype=np.float64) / SR


def db_to_amp(db: float) -> float:
    return 10.0 ** (db / 20.0)


def soft_clip(x: np.ndarray, drive: float = 1.0) -> np.ndarray:
    """Gentle saturation; keeps transients smooth without hard clipping."""
    return np.tanh(np.asarray(x, dtype=np.float64) * drive) / max(math.tanh(drive), 1e-9)


def envelope(n: int, attack: float = 0.003, release: float = 0.04,
             curve: float = 1.0, sustain: float = 1.0) -> np.ndarray:
    """Raised-cosine attack/release envelope with a stable middle section."""
    if n <= 1:
        return np.ones(max(n, 1), dtype=np.float64)
    a = min(int(attack * SR), n // 2)
    r = min(int(release * SR), n // 2)
    env = np.ones(n, dtype=np.float64) * sustain
    if a:
        u = np.linspace(0.0, 1.0, a, endpoint=False)
        env[:a] = 0.5 - 0.5 * np.cos(np.pi * u)
    if r:
        u = np.linspace(0.0, 1.0, r, endpoint=True)
        env[-r:] *= (0.5 + 0.5 * np.cos(np.pi * u))
    return np.maximum(env, 0.0) ** curve


def one_shot_fade(x: np.ndarray, fade_in_ms: float = 1.5,
                  fade_out_ms: float = 4.0) -> np.ndarray:
    """Tiny anti-click fades for one-shots only. Never use on looping assets."""
    y = np.array(x, dtype=np.float64, copy=True)
    n = len(y)
    fi = min(int(SR * fade_in_ms / 1000), n // 2)
    fo = min(int(SR * fade_out_ms / 1000), n // 2)
    if fi:
        ramp = np.sin(np.linspace(0.0, np.pi / 2.0, fi, endpoint=False)) ** 2
        y[:fi] *= ramp.reshape((-1,) + (1,) * (y.ndim - 1))
    if fo:
        ramp = np.cos(np.linspace(0.0, np.pi / 2.0, fo, endpoint=True)) ** 2
        y[-fo:] *= ramp.reshape((-1,) + (1,) * (y.ndim - 1))
    return y


def band_noise(duration: float, low_hz: float, high_hz: float,
               roll_hz: float = 120.0) -> np.ndarray:
    """FFT-shaped noise with smooth band edges (no scipy dependency)."""
    n = max(1, int(round(SR * duration)))
    noise = RNG.standard_normal(n)
    freqs = np.fft.rfftfreq(n, 1.0 / SR)
    lo = 1.0 / (1.0 + np.exp(np.clip((low_hz - freqs) / max(roll_hz, 1.0), -60, 60)))
    hi = 1.0 / (1.0 + np.exp(np.clip((freqs - high_hz) / max(roll_hz, 1.0), -60, 60)))
    shaped = np.fft.irfft(np.fft.rfft(noise) * lo * hi, n=n)
    rms = np.sqrt(np.mean(shaped * shaped)) + 1e-12
    return shaped / rms


def tone(freq: float, duration: float, phase: float = 0.0) -> np.ndarray:
    t = seconds(duration)
    return np.sin((2.0 * np.pi * freq * t) + phase)


def log_sweep(duration: float, f_start: float, f_end: float) -> np.ndarray:
    """Phase-continuous logarithmic frequency sweep."""
    t = seconds(duration)
    ratio = max(f_end, 1.0) / max(f_start, 1.0)
    if abs(math.log(ratio)) < 1e-8:
        phase = 2.0 * np.pi * f_start * t
    else:
        k = math.log(ratio) / duration
        phase = 2.0 * np.pi * (f_start * (np.exp(k * t) - 1.0) / k)
    return np.sin(phase)


def mix(*tracks: np.ndarray) -> np.ndarray:
    """Mix tracks safely, padding shorter tracks instead of truncating."""
    if not tracks:
        return np.zeros(1, dtype=np.float64)
    channels = max(1 if np.asarray(t).ndim == 1 else np.asarray(t).shape[1] for t in tracks)
    length = max(len(t) for t in tracks)
    out = np.zeros((length, channels), dtype=np.float64)
    for track in tracks:
        a = np.asarray(track, dtype=np.float64)
        if a.ndim == 1:
            a = a[:, None]
        if a.shape[1] == 1 and channels == 2:
            a = np.repeat(a, 2, axis=1)
        out[:len(a), :a.shape[1]] += a
    return out[:, 0] if channels == 1 else out


def delay(track: np.ndarray, ms: float, gain: float = 1.0) -> np.ndarray:
    a = np.asarray(track, dtype=np.float64) * gain
    pad_shape = (int(SR * ms / 1000.0),) + a.shape[1:]
    return np.concatenate([np.zeros(pad_shape, dtype=np.float64), a], axis=0)


def stereo(left: np.ndarray, right: np.ndarray) -> np.ndarray:
    """Build true stereo and pad to equal channel lengths."""
    n = max(len(left), len(right))
    l = np.pad(np.asarray(left, dtype=np.float64), (0, n - len(left)))
    r = np.pad(np.asarray(right, dtype=np.float64), (0, n - len(right)))
    return np.column_stack([l, r])


def make_seamless_loop(samples: np.ndarray, xfade_ms: float = 85.0) -> np.ndarray:
    """Rotate a crossfade seam to the start; preserves loop continuity.

    The tail fades into the head using equal-power curves. The crossfade is
    moved to the beginning so the end of the output naturally joins its start.
    Works on mono and stereo arrays and retains the original duration.
    """
    x = np.asarray(samples, dtype=np.float64)
    if len(x) < 16:
        return x.copy()
    xf = min(max(8, int(SR * xfade_ms / 1000.0)), len(x) // 4)
    head, tail = x[:xf], x[-xf:]
    theta = np.linspace(0.0, np.pi / 2.0, xf, endpoint=True)
    shape = (-1,) + (1,) * (x.ndim - 1)
    seam = tail * np.cos(theta).reshape(shape) + head * np.sin(theta).reshape(shape)
    middle = x[xf:-xf]
    return np.concatenate([seam, middle], axis=0)


def normalize_for_class(samples: np.ndarray, target_rms_db: float,
                        peak_limit: float = PEAK_LIMIT) -> np.ndarray:
    """One linked stereo gain stage: targets RMS while preserving stereo balance."""
    x = np.asarray(samples, dtype=np.float64)
    rms = float(np.sqrt(np.mean(x * x))) if x.size else 0.0
    peak = float(np.max(np.abs(x))) if x.size else 0.0
    if rms < 1e-10 or peak < 1e-10:
        return np.zeros_like(x)
    gain = db_to_amp(target_rms_db) / rms
    # Never boost a transient past the absolute peak ceiling.
    gain = min(gain, peak_limit / peak)
    y = x * gain
    return soft_clip(y, 1.05)


def write_wav(rel_path: str, audio: np.ndarray, target_rms_db: float = -25.0,
              is_loop: bool = False) -> None:
    """Write PCM16 WAV. Loop assets intentionally receive no fade-out."""
    full_path = ROOT_DIR / rel_path
    full_path.parent.mkdir(parents=True, exist_ok=True)
    x = np.asarray(audio, dtype=np.float64)
    if x.ndim not in (1, 2):
        raise ValueError(f"Expected mono/stereo audio for {rel_path}; got shape {x.shape}")
    if x.ndim == 2 and x.shape[1] != 2:
        raise ValueError(f"Stereo audio must have exactly 2 channels for {rel_path}")
    if not is_loop:
        x = one_shot_fade(x)
    x = normalize_for_class(x, target_rms_db)
    pcm = np.round(np.clip(x, -1.0, 1.0) * 32767.0).astype('<i2')
    with wave.open(str(full_path), 'wb') as wf:
        wf.setnchannels(1 if pcm.ndim == 1 else 2)
        wf.setsampwidth(2)
        wf.setframerate(SR)
        wf.writeframes(pcm.tobytes())


# ---------------------------------------------------------------------------
# Sound design building blocks
# ---------------------------------------------------------------------------

def synth_tick(duration: float = 0.035, high_freq: float = 2600.0,
               low_freq: float = 155.0, metallic: float = 0.65,
               noise_amount: float = 0.20) -> np.ndarray:
    t = seconds(duration)
    n = len(t)
    hi_env = np.exp(-t * 105.0)
    lo_env = np.exp(-t * 72.0)
    pitch_drop = low_freq * np.exp(-t * 34.0) + 42.0
    low_phase = 2.0 * np.pi * np.cumsum(pitch_drop) / SR
    hi = (np.sin(2 * np.pi * high_freq * t) +
          0.38 * np.sin(2 * np.pi * high_freq * 1.71 * t + 0.2)) * hi_env
    lo = np.sin(low_phase) * lo_env
    noise = band_noise(duration, 900.0, 9500.0, 500.0) * np.exp(-t * 190.0)
    return soft_clip(metallic * hi + (1.0 - metallic * 0.25) * lo + noise_amount * noise, 1.2)


def synth_sweep(duration: float = 0.24, f_start: float = 220.0,
                f_end: float = 1000.0, noise_amount: float = 0.28,
                harmonic: float = 0.55) -> np.ndarray:
    t = seconds(duration)
    n = len(t)
    env = np.sin(np.linspace(0.0, np.pi, n)) ** 1.25
    fundamental = log_sweep(duration, f_start, f_end)
    upper = log_sweep(duration, f_start * 2.01, f_end * 2.03)
    noise = band_noise(duration, min(f_start, f_end) * 0.75,
                       max(f_start, f_end) * 1.6, 130.0)
    return env * (harmonic * (fundamental + 0.22 * upper) + noise_amount * noise)


def synth_chime(notes: Iterable[float], note_duration: float = 0.12,
                gap: float = 0.055, softness: float = 0.8) -> np.ndarray:
    tracks = []
    for index, freq in enumerate(notes):
        t = seconds(note_duration)
        attack = 1.0 - np.exp(-t * 75.0)
        decay = np.exp(-t * (7.5 + 5.0 * softness))
        fundamental = np.sin(2 * np.pi * freq * t)
        partial_1 = 0.30 * np.sin(2 * np.pi * freq * 2.76 * t + 0.1)
        partial_2 = 0.10 * np.sin(2 * np.pi * freq * 5.4 * t + 0.3)
        note = (fundamental + partial_1 + partial_2) * attack * decay
        tracks.append(delay(note, index * gap * 1000.0))
    return mix(*tracks)


def synth_impact(duration: float = 0.20, f_start: float = 125.0,
                 f_end: float = 38.0, noise_amount: float = 0.22) -> np.ndarray:
    t = seconds(duration)
    u = t / max(duration, 1e-9)
    freq = f_end + (f_start - f_end) * np.exp(-u * 7.5)
    phase = 2.0 * np.pi * np.cumsum(freq) / SR
    body = np.sin(phase) * np.exp(-t * 14.0)
    click = band_noise(duration, 100.0, 4200.0, 350.0) * np.exp(-t * 145.0)
    return body + noise_amount * click


def synth_buzz(duration: float = 0.22, freq: float = 125.0,
               roughness: float = 0.18) -> np.ndarray:
    t = seconds(duration)
    env = np.sin(np.linspace(0.0, np.pi, len(t))) ** 0.8
    base = np.sin(2 * np.pi * freq * t)
    harmonics = 0.42 * np.sin(2 * np.pi * freq * 2.0 * t)
    harmonics += 0.18 * np.sin(2 * np.pi * freq * 3.0 * t)
    grit = band_noise(duration, 250.0, 1800.0, 180.0)
    return env * (base + harmonics + roughness * grit)


def synth_ratchet(duration: float = 0.42, rate_hz: float = 13.0,
                  decay: float = 0.8, brightness: float = 0.65) -> np.ndarray:
    """Mechanical ratchet texture with repeated decaying teeth."""
    n = int(SR * duration)
    out = np.zeros(n, dtype=np.float64)
    step = max(1, int(SR / rate_hz))
    click_len = int(SR * 0.028)
    click = synth_tick(0.028, 2250.0 + brightness * 900.0, 125.0, 0.8, 0.14)
    for start in range(0, n, step):
        amp = math.exp(-(start / SR) * decay)
        end = min(n, start + min(click_len, len(click)))
        out[start:end] += click[:end - start] * amp
    return out


def synth_wheel_loop(duration: float = 1.25) -> np.ndarray:
    """Nominal-speed wheel loop: air friction + rotor hum + cyclic ratchet."""
    t = seconds(duration)
    n = len(t)
    # Seven gentle mechanical pulses per second, with a softer secondary flutter.
    rotor_phase = 2.0 * np.pi * 7.0 * t
    pulse = (0.66 + 0.25 * np.sin(rotor_phase) +
             0.09 * np.sin(2.0 * rotor_phase + 0.4))
    air = band_noise(duration, 260.0, 1800.0, 150.0)
    grit = band_noise(duration, 1600.0, 5200.0, 400.0)
    # Slightly detuned motor tones create a tactile rotating mechanism.
    motor = (0.26 * np.sin(2.0 * np.pi * 116.0 * t) +
             0.12 * np.sin(2.0 * np.pi * 174.0 * t + 0.5) +
             0.06 * np.sin(2.0 * np.pi * 232.0 * t + 1.1))
    bed = pulse * (0.24 * air + 0.045 * grit + motor)
    # Repeating low-level ratchet teeth, phase locked to the rotor.
    click = synth_ratchet(duration, rate_hz=14.0, decay=0.0, brightness=0.48)
    mono = soft_clip(bed + 0.09 * click, 1.1)
    # Narrow stereo movement, but maintain a strong mono-compatible centre.
    pan = 0.5 + 0.10 * np.sin(2.0 * np.pi * 1.4 * t)
    left = mono * np.sqrt(1.0 - pan)
    right = mono * np.sqrt(pan)
    return make_seamless_loop(stereo(left, right), 95.0)


def synth_scan_loop(duration: float = 1.2) -> np.ndarray:
    t = seconds(duration)
    # Integer-cycle modulation makes the scan repeat predictably.
    phase_mod = 2.0 * np.pi * 2.0 * t
    inst_freq = 410.0 + 370.0 * (0.5 - 0.5 * np.cos(phase_mod))
    phase = 2.0 * np.pi * np.cumsum(inst_freq) / SR
    pulse = 0.40 + 0.60 * (0.5 + 0.5 * np.sin(phase_mod - 0.8))
    carrier = np.sin(phase) + 0.18 * np.sin(phase * 2.0)
    return make_seamless_loop(carrier * pulse, 70.0)


def build_all() -> int:
    """Create the complete 46-file sound library."""
    # 1. Wheel (6)
    start_l = mix(synth_impact(0.15, 132, 48), synth_sweep(0.26, 190, 920, 0.34, 0.52))
    start_r = mix(synth_impact(0.15, 132, 48), delay(synth_sweep(0.26, 205, 980, 0.34, 0.52), 5))
    write_wav("Wheel/wheel_spin_start.wav", stereo(start_l, start_r), -22.5)
    write_wav("Wheel/wheel_spin_loop.wav", synth_wheel_loop(), -27.0, is_loop=True)
    write_wav("Wheel/wheel_sector_tick.wav", synth_tick(0.030, 2860, 158, 0.72, 0.13), -31.0)
    stop = mix(synth_impact(0.19, 148, 36), delay(synth_tick(0.052, 2050, 115, 0.82, 0.12), 14),
               delay(synth_chime([660, 990], 0.065, 0.035), 28))
    write_wav("Wheel/wheel_spin_stop.wav", stop, -22.5)
    fast_l = synth_sweep(0.34, 270, 1680, 0.48, 0.60)
    fast_r = delay(synth_sweep(0.34, 295, 1780, 0.48, 0.60), 7)
    write_wav("Wheel/wheel_fast_spin.wav", stereo(fast_l, fast_r), -23.0)
    snap = mix(synth_tick(0.035, 3150, 148, 0.78, 0.10), delay(synth_chime([960, 1280], 0.060, 0.032), 10))
    write_wav("Wheel/wheel_selection_snap.wav", snap, -23.5)

    # 2. Hover (4) — deliberately quiet and very short.
    write_wav("Hover/ui_hover.wav", synth_tick(0.060, 3450, 225, 0.86, 0.09), -34.0)
    game_hover = mix(synth_tick(0.048, 2480, 150, 0.62, 0.11),
                     delay(synth_chime([660, 990], 0.050, 0.025), 9))
    write_wav("Hover/game_hover.wav", game_hover, -31.5)
    write_wav("Hover/button_hover.wav", synth_sweep(0.066, 1180, 1820, 0.16, 0.60), -34.0)
    write_wav("Hover/menu_item_hover.wav", synth_tick(0.056, 3020, 245, 0.80, 0.08), -34.0)

    # 3. Game (5)
    select = mix(synth_impact(0.13, 118, 42), delay(synth_chime([620, 930], 0.09, 0.048), 15))
    write_wav("Game/game_select.wav", select, -23.0)
    launch_l = mix(synth_impact(0.26, 105, 34, 0.20), delay(synth_sweep(0.44, 145, 1420, 0.28, 0.68), 36))
    launch_r = mix(synth_impact(0.26, 105, 34, 0.20), delay(synth_sweep(0.44, 152, 1490, 0.28, 0.68), 43))
    write_wav("Game/game_launch.wav", stereo(launch_l, launch_r), -21.0)
    write_wav("Game/game_launch_success.wav", synth_chime([523.25, 659.25, 1046.5], 0.13, 0.068), -25.0)
    write_wav("Game/game_launch_failed.wav", synth_buzz(0.17, 142, 0.16), -26.0)
    exit_l = synth_sweep(0.38, 760, 125, 0.20, 0.68)
    exit_r = delay(synth_sweep(0.38, 740, 118, 0.20, 0.68), 7)
    write_wav("Game/game_exit.wav", stereo(exit_l, exit_r), -26.0)

    # 4. Navigation (7)
    write_wav("Navigation/navigation_open.wav", synth_sweep(0.19, 240, 850, 0.28, 0.45), -29.0)
    write_wav("Navigation/navigation_close.wav", synth_sweep(0.17, 820, 225, 0.24, 0.42), -29.5)
    write_wav("Navigation/navigation_switch.wav", synth_tick(0.040, 2750, 178, 0.76, 0.10), -31.0)
    write_wav("Navigation/panel_expand.wav", synth_sweep(0.22, 210, 735, 0.30, 0.56), -28.5)
    write_wav("Navigation/panel_collapse.wav", synth_sweep(0.20, 700, 195, 0.28, 0.52), -29.0)
    write_wav("Navigation/popup_open.wav", synth_sweep(0.105, 420, 1160, 0.14, 0.76), -29.5)
    write_wav("Navigation/popup_close.wav", synth_sweep(0.090, 1030, 390, 0.14, 0.72), -30.0)

    # 5. UI (7)
    write_wav("UI/button_click.wav", synth_tick(0.038, 2320, 142, 0.68, 0.10), -29.0)
    confirm = mix(synth_tick(0.038, 2350, 145, 0.66, 0.09), delay(synth_chime([740, 1110], 0.080, 0.045), 12))
    write_wav("UI/button_confirm.wav", confirm, -24.0)
    write_wav("UI/button_disabled.wav", synth_buzz(0.070, 92, 0.08), -34.0)
    toggle_on = mix(synth_tick(0.034, 2600, 160, 0.75, 0.08), delay(synth_chime([880, 1175], 0.060, 0.035), 10))
    write_wav("UI/toggle_on.wav", toggle_on, -26.0)
    write_wav("UI/toggle_off.wav", synth_tick(0.030, 1830, 128, 0.63, 0.08), -29.0)
    write_wav("UI/slider_tick.wav", synth_tick(0.018, 3550, 260, 0.85, 0.06), -35.0)
    write_wav("UI/settings_saved.wav", synth_chime([784.0, 1046.5], 0.105, 0.062), -26.0)

    # 6. Game Guard (6)
    guard_on = mix(synth_impact(0.16, 132, 42), delay(synth_sweep(0.31, 235, 1160, 0.23, 0.72), 38))
    write_wav("GameGuard/guard_activate.wav", guard_on, -23.5)
    guard_off = mix(synth_sweep(0.27, 1030, 205, 0.23, 0.66), delay(synth_tick(0.042, 1720, 108, 0.62, 0.09), 190))
    write_wav("GameGuard/guard_deactivate.wav", guard_off, -26.0)
    write_wav("GameGuard/guard_success.wav", synth_chime([587.33, 880.0], 0.12, 0.072), -25.0)
    write_wav("GameGuard/guard_warning.wav", synth_chime([740.0, 622.25], 0.105, 0.12, 0.65), -24.5)
    write_wav("GameGuard/guard_error.wav", synth_buzz(0.25, 112, 0.23), -25.0)
    write_wav("GameGuard/guard_scan.wav", synth_scan_loop(), -30.0, is_loop=True)

    # 7. Notifications (7)
    write_wav("Notifications/notification_info.wav", synth_chime([659.25, 880.0], 0.095, 0.058), -27.0)
    write_wav("Notifications/notification_success.wav", synth_chime([659.25, 987.77], 0.12, 0.066), -25.0)
    write_wav("Notifications/notification_warning.wav", synth_chime([830.61, 698.46], 0.105, 0.078, 0.7), -25.0)
    write_wav("Notifications/notification_error.wav", synth_buzz(0.18, 130, 0.20), -26.0)
    write_wav("Notifications/notification_update.wav", synth_chime([523.25, 783.99, 1046.5], 0.115, 0.058), -26.0)
    write_wav("Notifications/loading_start.wav", synth_sweep(0.13, 340, 710, 0.16, 0.68), -31.0)
    write_wav("Notifications/loading_complete.wav", synth_chime([783.99, 1174.66], 0.115, 0.057), -26.5)

    # 8. System (4)
    startup_l = mix(synth_impact(0.30, 95, 30, 0.16),
                    synth_sweep(0.76, 125, 940, 0.25, 0.70),
                    delay(synth_chime([659.25, 987.77], 0.20, 0.085), 470))
    startup_r = mix(synth_impact(0.30, 95, 30, 0.16),
                    delay(synth_sweep(0.76, 132, 980, 0.25, 0.70), 9),
                    delay(synth_chime([659.25, 987.77], 0.20, 0.085), 480))
    write_wav("System/application_startup.wav", stereo(startup_l, startup_r), -23.0)
    shutdown_l = synth_sweep(0.48, 790, 92, 0.24, 0.70)
    shutdown_r = delay(synth_sweep(0.48, 770, 88, 0.24, 0.70), 8)
    write_wav("System/application_shutdown.wav", stereo(shutdown_l, shutdown_r), -27.0)
    write_wav("System/library_refresh.wav", synth_sweep(0.29, 350, 1240, 0.22, 0.64), -28.0)
    write_wav("System/library_discovered.wav", synth_chime([587.33, 739.99, 1174.66], 0.115, 0.058), -25.5)

    # Documentation, mapping and licensing note.
    licenses = ROOT_DIR / "LICENSES"
    licenses.mkdir(parents=True, exist_ok=True)
    (licenses / "ASSET_ORIGIN.txt").write_text(
        "Radial Launcher Sound Pack v2\n"
        "All included WAV files are original procedural synthesis generated by\n"
        "RadialLauncher_SoundGenerator_v2.py. No third-party recordings or\n"
        "sample libraries are embedded in these assets.\n\n"
        "The project owner may use and modify these generated files in Radial\n"
        "Launcher. Confirm the project's preferred distribution license before\n"
        "redistributing the sound pack as a standalone asset library.\n",
        encoding="utf-8",
    )
    (ROOT_DIR / "README.txt").write_text(
        "RADIAL LAUNCHER — SOUND PACK V2\n\n"
        "Format: PCM WAV, 48,000 Hz, 16-bit.\n"
        "Wheel/wheel_spin_loop.wav and GameGuard/guard_scan.wav are seamless\n"
        "loop assets. They are intentionally written without one-shot fades.\n\n"
        "Wheel integration notes:\n"
        "- Start wheel_spin_start.wav when actual rotation begins.\n"
        "- Loop wheel_spin_loop.wav only while the wheel is moving.\n"
        "- Trigger wheel_sector_tick.wav at actual sector crossings.\n"
        "- Slightly adjust loop playback rate/pitch to follow wheel angular speed\n"
        "  (or map volume to speed if playback-rate control is unavailable).\n"
        "- Fade out the loop in the audio engine when decelerating; then play\n"
        "  wheel_spin_stop.wav once the wheel settles.\n"
        "- Do not play spin sounds for simple hover changes.\n\n"
        "Mixing notes:\n"
        "Files use category-specific RMS targets and a linked stereo gain stage.\n"
        "They are not intended to be normalized again individually by the app.\n"
        "Keep a master/UI/effects/notification volume mix in the application.\n",
        encoding="utf-8",
    )

    return 46


if __name__ == "__main__":
    count = build_all()
    print(f"Done: generated {count} WAV files in '{ROOT_DIR.resolve()}'.")
    print("Sample rate: 48 kHz | PCM: 16-bit | Loop assets: 2")
