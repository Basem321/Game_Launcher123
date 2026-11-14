#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using NAudio.CoreAudioApi;
using NAudio.Wave;
using NAudio.Wave.SampleProviders;

namespace RadialLauncher
{
    /// <summary>
    /// UI sound effects (hover tick / click launch).
    ///
    /// The WAV files ship as embedded resources under assets/sounds/ (no disk paths),
    /// are decoded exactly once into float sample buffers at first use, and are played
    /// through a single shared WaveOutEvent with a MixingSampleProvider — so a new sound
    /// starts instantly (no MediaPlayer open-latency) and never cuts off the sound before it.
    /// Every failure (no output device, bad file, driver error) is swallowed and logged.
    /// </summary>
    public static class SoundService
    {
        /// <summary>Minimum gap between two hover ticks (ms) so fast wheel spinning doesn't turn into a buzz.</summary>
        private const int HoverThrottleMs = 60;

        private static readonly object _lock = new();
        private static bool _deviceFailed;                  // device init failed -> stay silent
        private static WaveOutEvent? _output;
        private static MixingSampleProvider? _mixer;
        private static ThreadSafeMixer? _safeMixer;

        private static CachedSound? _hover;
        private static CachedSound? _click;
        private static long _lastHoverTick = long.MinValue;
        private static volatile bool _videoFullscreen;      // hero trailer in fullscreen -> no UI sounds

        /// <summary>Whether the embedded sound pack was found; false = stay silent forever.</summary>
        private static bool _packLoaded;
        private static readonly string? _packMissingReason;

        static SoundService()
        {
            try
            {
                string prefix = typeof(SoundService).Namespace + ".assets.sounds.";
                _pack = Assembly.GetExecutingAssembly()
                    .GetManifestResourceNames()
                    .Where(n => n.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                    .Select(n => (name: n, key: n.Substring(prefix.Length)))
                    .OrderBy(p => p.key, StringComparer.OrdinalIgnoreCase)
                    .ToList();

                // Any *.wav under assets/sounds/ works: hover*.wav / click*.wav.
                // Sorted keys make hover_1_soft_tick.wav the deterministic default tick.
                HoverKey = _pack.Select(p => p.key).FirstOrDefault(k => k.StartsWith("hover", StringComparison.OrdinalIgnoreCase)) ?? "";
                ClickKey = _pack.Select(p => p.key).FirstOrDefault(k => k.StartsWith("click", StringComparison.OrdinalIgnoreCase)) ?? "";

                _packLoaded = _pack.Count > 0;
                _packMissingReason = _packLoaded ? null : "no embedded wav resources found (assets/sounds/*.wav)";
            }
            catch (Exception ex)
            {
                _packMissingReason = ex.Message;
            }
        }

        private static List<(string name, string key)> _pack = new();
        private static string HoverKey = "";
        private static string ClickKey = "";

        /// <summary>Called by the hero card when the trailer enters/leaves fullscreen:
        /// wheel ticks are muted during fullscreen playback.</summary>
        public static void SetVideoFullscreen(bool fullscreen)
        {
            _videoFullscreen = fullscreen;
        }

        /// <summary>Short tick when the selected wheel slice actually changes.
        /// Throttled to one tick per 60ms; silently ignored in fullscreen video mode.</summary>
        public static void Hover()
        {
            if (_videoFullscreen) return;
            long now = Environment.TickCount64;
            if (now - _lastHoverTick < HoverThrottleMs) return;
            _lastHoverTick = now;
            Play(HoverKey, Volume);
        }

        /// <summary>Launch / activate click. Never throttled (a click must always be felt).</summary>
        public static void Click()
        {
            _lastHoverTick = Environment.TickCount64;   // the click subsumes an imminent hover tick
            Play(ClickKey, Math.Min(1.0, Volume * 1.35));
        }

        /// <summary>Master volume 0..1 from settings.json (default 0.4 = low).</summary>
        private static double Volume
        {
            get
            {
                try
                {
                    double v = AppSettings.Current.SoundVolume;
                    if (double.IsNaN(v) || double.IsInfinity(v)) return 0.4;
                    return Math.Clamp(v, 0.0, 1.0);
                }
                catch { return 0.4; }
            }
        }

        private static void Play(string key, double volume)
        {
            if (!_packLoaded) return;
            try
            {
                if (!AppSettings.Current.SoundsEnabled) return;
            }
            catch { }

            if (string.IsNullOrEmpty(key)) return;
            try
            {
                CachedSound? sound = GetOrLoad(key);
                if (sound == null) return;

                if (!EnsureDevice())
                    return;

                var input = new VolumeSampleProvider(new SafeSampleProvider(new CachedSoundSampleProvider(sound)))
                {
                    Volume = (float)Math.Clamp(volume, 0f, 1f)
                };
                _safeMixer?.AddInput(input);
            }
            catch (Exception ex)
            {
                Log("play", key, ex.Message);
            }
        }

        private static CachedSound? GetOrLoad(string key)
        {
            // Decode once, keep in memory forever (sounds are a few KB each).
            if (key == HoverKey && _hover != null) return _hover;
            if (key == ClickKey && _click != null) return _click;

            lock (_lock)
            {
                if (key == HoverKey && _hover != null) return _hover;
                if (key == ClickKey && _click != null) return _click;

                var entry = _pack.FirstOrDefault(p => string.Equals(p.key, key, StringComparison.OrdinalIgnoreCase));
                if (entry.name == null)
                {
                    Log("load", key, "resource not found");
                    return null;
                }

                using Stream? stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(entry.name);
                if (stream == null)
                {
                    Log("load", key, "stream null");
                    return null;
                }
                using var ms = new MemoryStream();
                stream.CopyTo(ms);
                var sound = new CachedSound(ms.ToArray());
                if (key == HoverKey) _hover = sound;
                else if (key == ClickKey) _click = sound;
                return sound;
            }
        }

        /// <summary>Lazily open the shared output device; returns false (and stays silent) when
        /// there is no audio output or the driver refuses. Never throws.</summary>
        private static bool EnsureDevice()
        {
            if (_deviceFailed) return false;
            lock (_lock)
            {
                if (_deviceFailed) return false;
                if (_output != null) return true;
                try
                {
                    // No render endpoints -> stay silent forever (headless / muted machine).
                    var devices = new MMDeviceEnumerator().EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active);
                    if (devices.Count == 0)
                    {
                        _deviceFailed = true;
                        Log("device", "init", "no audio output device — UI sounds disabled");
                        return false;
                    }

                    // 44.1 kHz stereo float mixing bus. ReadFully keeps the device streaming
                    // silence between sounds so short ticks never pop/cut. The wrapper locks
                    // Read (audio thread) against AddInput (UI thread).
                    _mixer = new MixingSampleProvider(WaveFormat.CreateIeeeFloatWaveFormat(44100, 2))
                    {
                        ReadFully = true
                    };
                    _safeMixer = new ThreadSafeMixer(_mixer);
                    _output = new WaveOutEvent
                    {
                        DesiredLatency = 120,
                        NumberOfBuffers = 4
                    };
                    _output.Init(_safeMixer);
                    _output.Play();
                    return true;
                }
                catch (Exception ex)
                {
                    _deviceFailed = true;
                    try { _output?.Dispose(); } catch { }
                    _output = null;
                    _mixer = null;
                    _safeMixer = null;
                    Log("device", "init", ex.Message);
                    return false;
                }
            }
        }

        /// <summary>Serializes mixer access: WaveOutEvent reads on its callback thread while
        /// the UI thread adds new inputs — MixingSampleProvider alone is not thread-safe.
        /// Also bridges the byte-based IWaveProvider interface to the float-based mixer.</summary>
        private sealed class ThreadSafeMixer : IWaveProvider
        {
            private readonly MixingSampleProvider _inner;
            private float[]? _scratch;
            public ThreadSafeMixer(MixingSampleProvider inner) { _inner = inner; }

            public WaveFormat WaveFormat => _inner.WaveFormat;

            public int Read(byte[] buffer, int offset, int count)
            {
                int floatsNeeded = count / 4;
                if (_scratch == null || _scratch.Length < floatsNeeded)
                    _scratch = new float[floatsNeeded];
                lock (_lock)
                {
                    int read = _inner.Read(_scratch, 0, floatsNeeded);
                    if (read > 0) Buffer.BlockCopy(_scratch, 0, buffer, offset, read * 4);
                    return read * 4;
                }
            }

            public void AddInput(ISampleProvider input)
            {
                lock (_lock)
                {
                    _inner.AddMixerInput(input);
                }
            }
        }

        /// <summary>Sound pre-decoded into memory: raw float samples + format.</summary>
        private sealed class CachedSound
        {
            public readonly float[] Samples;
            public readonly WaveFormat Format;

            public CachedSound(byte[] wavBytes)
            {
                using var ms = new MemoryStream(wavBytes);
                using var reader = new WaveFileReader(ms);
                ISampleProvider sp = reader.ToSampleProvider();

                // Normalize everything to the mixing bus format so any wav works.
                if (sp.WaveFormat.SampleRate != 44100)
                    sp = new WdlResamplingSampleProvider(sp, 44100);
                if (sp.WaveFormat.Channels == 1)
                    sp = new MonoToStereoSampleProvider(sp);
                else if (sp.WaveFormat.Channels > 2)
                    sp = sp.ToStereo();

                Format = WaveFormat.CreateIeeeFloatWaveFormat(44100, 2);
                var samples = new List<float>(reader.Length > 0 ? (int)(reader.Length / 2) : 8192);
                float[] buffer = new float[44100 * 2];
                int read;
                while ((read = sp.Read(buffer, 0, buffer.Length)) > 0)
                    samples.AddRange(new ArraySegment<float>(buffer, 0, read));
                Samples = samples.ToArray();
            }
        }

        /// <summary>Plays a CachedSound to completion.</summary>
        private sealed class CachedSoundSampleProvider : ISampleProvider
        {
            private readonly CachedSound _sound;
            private int _pos;

            public CachedSoundSampleProvider(CachedSound sound) { _sound = sound; }

            public WaveFormat WaveFormat => _sound.Format;

            public int Read(float[] buffer, int offset, int count)
            {
                int available = _sound.Samples.Length - _pos;
                if (available <= 0) return 0;
                int n = Math.Min(count, available);
                Array.Copy(_sound.Samples, _pos, buffer, offset, n);
                _pos += n;
                return n;
            }
        }

        /// <summary>Guards the mixer callback: any provider exception becomes silence
        /// instead of an unhandled exception on the audio thread.</summary>
        private sealed class SafeSampleProvider : ISampleProvider
        {
            private readonly ISampleProvider _inner;
            public SafeSampleProvider(ISampleProvider inner) { _inner = inner; }
            public WaveFormat WaveFormat => _inner.WaveFormat;

            public int Read(float[] buffer, int offset, int count)
            {
                try { return _inner.Read(buffer, offset, count); }
                catch { return 0; }
            }
        }

        private static void Log(string source, string detail, string message)
        {
            try { System.Diagnostics.Debug.WriteLine($"[sound] {source}/{detail}: {message}"); } catch { }
            try { MediaLookupDiagnostics.WriteLog("(sound)", source + "/" + detail, message); } catch { }
        }
    }
}
