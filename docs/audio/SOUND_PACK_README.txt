RADIAL LAUNCHER — SOUND PACK V2

Format: PCM WAV, 48,000 Hz, 16-bit.
Wheel/wheel_spin_loop.wav and GameGuard/guard_scan.wav are seamless
loop assets. They are intentionally written without one-shot fades.

Wheel integration notes:
- Start wheel_spin_start.wav when actual rotation begins.
- Loop wheel_spin_loop.wav only while the wheel is moving.
- Trigger wheel_sector_tick.wav at actual sector crossings.
- Slightly adjust loop playback rate/pitch to follow wheel angular speed
  (or map volume to speed if playback-rate control is unavailable).
- Fade out the loop in the audio engine when decelerating; then play
  wheel_spin_stop.wav once the wheel settles.
- Do not play spin sounds for simple hover changes.

Mixing notes:
Files use category-specific RMS targets and a linked stereo gain stage.
They are not intended to be normalized again individually by the app.
Keep a master/UI/effects/notification volume mix in the application.
