#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Media;
using System.Reflection;
using System.Threading;
using NAudio.CoreAudioApi;
using NAudio.Wave;
using NAudio.Wave.SampleProviders;

namespace RadialLauncher
{
    /// <summary>
    /// UI sound effects (hover tick / click launch).
    ///
    /// The WAV files ship as embedded resources under assets/sounds/ (no disk paths),
    /// are decoded into memory at first use, and are played through NAudio WaveOutEvent
    /// with a 16-bit PCM mixing bus. If driver/hardware issues prevent WaveOutEvent,
    /// it automatically falls back to WasapiOut or System.Media.SoundPlayer so sounds
    /// always play reliably on any system.
    /// </summary>
    public static class SoundService
    {
        /// <summary>Minimum gap between two hover ticks (ms) so fast wheel spinning doesn't turn into a buzz.</summary>
        private const int HoverThrottleMs = 60;

        private static readonly object _initLock = new();
        private static readonly object _mixerLock = new();
        private static IWavePlayer? _output;
        private static MixingSampleProvider? _mixer;

        private static readonly Dictionary<string, CachedSound> _cache = new(StringComparer.OrdinalIgnoreCase);
        private static readonly Dictionary<string, byte[]> _rawWavCache = new(StringComparer.OrdinalIgnoreCase);

        private static long _lastHoverTick = long.MinValue;
        private static volatile bool _videoFullscreen;

        private static bool _packLoaded;
        private static readonly string? _packMissingReason;

        static SoundService()
        {
            try
            {
                var asm = Assembly.GetExecutingAssembly();
                var names = asm.GetManifestResourceNames();
                _pack = names
                    .Where(n => n.EndsWith(".wav", StringComparison.OrdinalIgnoreCase))
                    .Select(n =>
                    {
                        int robotIdx = n.IndexOf("Robot_sounds.", StringComparison.OrdinalIgnoreCase);
                        int soundsIdx = n.IndexOf("sounds.", StringComparison.OrdinalIgnoreCase);
                        string key = robotIdx >= 0
                            ? n.Substring(robotIdx + "Robot_sounds.".Length)
                            : (soundsIdx >= 0 ? n.Substring(soundsIdx + "sounds.".Length) : n);
                        return (name: n, key: key);
                    })
                    .OrderBy(p => p.key, StringComparer.OrdinalIgnoreCase)
                    .ToList();

                HoverKey = _pack.Select(p => p.key).FirstOrDefault(k => string.Equals(k, "hover.wav", StringComparison.OrdinalIgnoreCase))
                    ?? _pack.Select(p => p.key).FirstOrDefault(k => k.StartsWith("hover", StringComparison.OrdinalIgnoreCase)) ?? "";
                ClickKey = _pack.Select(p => p.key).FirstOrDefault(k => string.Equals(k, "click.wav", StringComparison.OrdinalIgnoreCase))
                    ?? _pack.Select(p => p.key).FirstOrDefault(k => k.StartsWith("click", StringComparison.OrdinalIgnoreCase)) ?? "";

                _packLoaded = _pack.Count > 0;
                _packMissingReason = _packLoaded ? null : "no embedded wav resources found (assets/sounds/*.wav)";
                Log("init", "pack", $"loaded={_packLoaded}, count={_pack.Count}, hover='{HoverKey}', click='{ClickKey}'");
            }
            catch (Exception ex)
            {
                _packMissingReason = ex.Message;
                Log("init", "pack", $"FAILED: {ex.Message}");
            }
        }

        private static List<(string name, string key)> _pack = new();
        private static string HoverKey = "";
        private static string ClickKey = "";

        public static void SetVideoFullscreen(bool fullscreen)
        {
            _videoFullscreen = fullscreen;
        }

        public static void Hover()
        {
            if (_videoFullscreen) return;
            long now = Environment.TickCount64;
            if (now - _lastHoverTick < HoverThrottleMs) return;
            _lastHoverTick = now;
            Play(HoverKey, Volume);
        }

        public static void SpinTick()
        {
            if (_videoFullscreen) return;
            Play(HoverKey, Math.Clamp(Volume * 0.40, 0.04, 0.45));
        }

        public static void Click()
        {
            _lastHoverTick = Environment.TickCount64;
            Play(ClickKey, Math.Min(1.0, Volume * 1.35));
        }

        public static void PlayRobot(string soundName, double volumeScale = 1.0)
        {
            if (_videoFullscreen || string.IsNullOrWhiteSpace(soundName)) return;
            string key = soundName.EndsWith(".wav", StringComparison.OrdinalIgnoreCase)
                ? soundName
                : soundName + ".wav";
            Play(key, Math.Clamp(Volume * volumeScale, 0.0, 1.0));
        }

        private static double Volume
        {
            get
            {
                try
                {
                    double v = AppSettings.Current.SoundVolume;
                    if (double.IsNaN(v) || double.IsInfinity(v)) return 0.75;
                    return Math.Clamp(v, 0.0, 1.0);
                }
                catch { return 0.75; }
            }
        }

        public static string GetDiagnostics()
        {
            return $"pack={_packLoaded}({_pack.Count}), hover='{HoverKey}', click='{ClickKey}', " +
                   $"output={(_output != null ? _output.PlaybackState.ToString() : "null")}, " +
                   $"vol={Volume:F2}, enabled={SafeGetEnabled()}, fullscreen={_videoFullscreen}";
        }

        private static bool SafeGetEnabled()
        {
            try { return AppSettings.Current.SoundsEnabled; } catch { return true; }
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

                if (EnsureDevice() && _mixer != null)
                {
                    var cached = new CachedSoundSampleProvider(sound);
                    var safe = new SafeSampleProvider(cached);
                    var vol = new VolumeSampleProvider(safe)
                    {
                        Volume = (float)Math.Clamp(volume, 0.0, 1.0)
                    };

                    lock (_mixerLock)
                    {
                        _mixer.AddMixerInput(vol);
                    }
                }
                else
                {
                    // Fallback: System.Media.SoundPlayer
                    PlayFallback(key);
                }
            }
            catch (Exception ex)
            {
                Log("play", key, ex.Message);
                PlayFallback(key);
            }
        }

        private static void PlayFallback(string key)
        {
            try
            {
                byte[]? bytes;
                lock (_initLock) _rawWavCache.TryGetValue(key, out bytes);
                if (bytes == null || bytes.Length == 0) return;
                using var ms = new MemoryStream(bytes);
                using var player = new SoundPlayer(ms);
                player.Play();
            }
            catch { }
        }

        private static CachedSound? GetOrLoad(string key)
        {
            lock (_initLock)
            {
                if (_cache.TryGetValue(key, out CachedSound? cached)) return cached;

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
                byte[] wavBytes = ms.ToArray();

                _rawWavCache[key] = wavBytes;
                var sound = new CachedSound(wavBytes);
                Log("load", key, $"loaded {wavBytes.Length}B, samples={sound.Samples.Length}, peak={sound.PeakAmplitude:F3}");

                _cache[key] = sound;
                return sound;
            }
        }

        private static bool EnsureDevice()
        {
            if (_output != null && _output.PlaybackState == PlaybackState.Playing) return true;

            lock (_initLock)
            {
                if (_output != null && _output.PlaybackState == PlaybackState.Playing) return true;

                // Attempt 1: WaveOutEvent with 16-bit PCM bridge
                try
                {
                    var mixer = new MixingSampleProvider(WaveFormat.CreateIeeeFloatWaveFormat(44100, 2))
                    {
                        ReadFully = true
                    };
                    var bridge = new Pcm16WaveProvider(mixer);

                    var waveOut = new WaveOutEvent
                    {
                        DesiredLatency = 100,
                        NumberOfBuffers = 3
                    };
                    waveOut.Init(bridge);
                    waveOut.Play();

                    _mixer = mixer;
                    _output = waveOut;
                    Log("device", "init", $"WaveOutEvent OK (latency={waveOut.DesiredLatency}ms)");
                    return true;
                }
                catch (Exception ex1)
                {
                    Log("device", "init", $"WaveOutEvent failed: {ex1.Message}, trying WasapiOut...");
                }

                // Attempt 2: WasapiOut with shared mode
                try
                {
                    var mixer = new MixingSampleProvider(WaveFormat.CreateIeeeFloatWaveFormat(44100, 2))
                    {
                        ReadFully = true
                    };
                    var bridge = new Pcm16WaveProvider(mixer);

                    var wasapi = new WasapiOut(AudioClientShareMode.Shared, 100);
                    wasapi.Init(bridge);
                    wasapi.Play();

                    _mixer = mixer;
                    _output = wasapi;
                    Log("device", "init", "WasapiOut OK");
                    return true;
                }
                catch (Exception ex2)
                {
                    Log("device", "init", $"WasapiOut failed: {ex2.Message}");
                }

                _output = null;
                _mixer = null;
                return false;
            }
        }

        /// <summary>
        /// Converts IEEE Float audio from MixingSampleProvider to standard 16-bit signed PCM
        /// for maximum compatibility with any Windows audio driver and device.
        /// </summary>
        private sealed class Pcm16WaveProvider : IWaveProvider
        {
            private readonly ISampleProvider _source;
            private float[]? _scratch;

            public Pcm16WaveProvider(ISampleProvider source)
            {
                _source = source;
                WaveFormat = new WaveFormat(44100, 16, 2);
            }

            public WaveFormat WaveFormat { get; }

            public int Read(byte[] buffer, int offset, int count)
            {
                int samplesNeeded = count / 2; // 16-bit = 2 bytes per sample
                if (_scratch == null || _scratch.Length < samplesNeeded)
                    _scratch = new float[samplesNeeded];

                int samplesRead;
                lock (_mixerLock)
                {
                    samplesRead = _source.Read(_scratch, 0, samplesNeeded);
                }

                int outOffset = offset;
                for (int i = 0; i < samplesRead; i++)
                {
                    float s = _scratch[i];
                    short val = (short)Math.Clamp((int)(s * 32767f), -32768, 32767);
                    buffer[outOffset++] = (byte)(val & 0xFF);
                    buffer[outOffset++] = (byte)((val >> 8) & 0xFF);
                }

                int bytesWritten = samplesRead * 2;
                if (bytesWritten < count)
                {
                    Array.Clear(buffer, offset + bytesWritten, count - bytesWritten);
                }

                return count;
            }
        }

        private sealed class CachedSound
        {
            public readonly float[] Samples;
            public readonly WaveFormat Format;
            public readonly float PeakAmplitude;

            public CachedSound(byte[] wavBytes)
            {
                using var ms = new MemoryStream(wavBytes);
                using var reader = new WaveFileReader(ms);
                ISampleProvider sp = reader.ToSampleProvider();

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

                float maxSample = 0f;
                for (int i = 0; i < samples.Count; i++)
                {
                    float a = Math.Abs(samples[i]);
                    if (a > maxSample) maxSample = a;
                }

                PeakAmplitude = maxSample;

                // Normalize quiet sounds so they are crisp, punchy and audible
                if (maxSample > 0.001f && maxSample < 0.85f)
                {
                    float factor = 0.95f / maxSample;
                    for (int i = 0; i < samples.Count; i++)
                        samples[i] *= factor;
                }

                Samples = samples.ToArray();
            }
        }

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
            string line = $"[sound] {source}/{detail}: {message}";
            try { System.Diagnostics.Debug.WriteLine(line); } catch { }
            try { MediaLookupDiagnostics.WriteLog("(sound)", source + "/" + detail, message); } catch { }
            try
            {
                string logDir = Path.Combine(
                    RadialLauncher.Infrastructure.Storage.AppPaths.ResolveAppDataDir(),
                    "logs");
                if (!Directory.Exists(logDir)) Directory.CreateDirectory(logDir);
                string logFile = Path.Combine(logDir, "sound.log");
                File.AppendAllText(logFile, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff}\t{line}\n");
            }
            catch { }
        }
    }
}
