#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RadialLauncher;

/// <summary>Maps semantic mascot events to audio files, probabilities, cooldowns, and easter-egg gating.</summary>
public sealed class MascotSoundMap
{
    private readonly Dictionary<string, MascotSoundRule> _events;
    private readonly Dictionary<string, long> _lastPlayedMs = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, int> _altIndex = new(StringComparer.OrdinalIgnoreCase);
    private readonly object _gate = new();

    private static readonly Lazy<MascotSoundMap> DefaultInstance = new(LoadDefault);
    public static MascotSoundMap Default => DefaultInstance.Value;

    public MascotSoundMap(Dictionary<string, MascotSoundRule> events)
    {
        _events = new Dictionary<string, MascotSoundRule>(events, StringComparer.OrdinalIgnoreCase);
    }

    public static MascotSoundMap Load(string json)
    {
        var doc = JsonSerializer.Deserialize<MascotSoundConfig>(json);
        return new MascotSoundMap(doc?.Events ?? new Dictionary<string, MascotSoundRule>());
    }

    private static MascotSoundMap LoadDefault()
    {
        var asm = Assembly.GetExecutingAssembly();
        string? resName = asm.GetManifestResourceNames()
            .FirstOrDefault(n => n.EndsWith("mascot.sounds.json", StringComparison.OrdinalIgnoreCase));
        if (resName != null)
        {
            using Stream? stream = asm.GetManifestResourceStream(resName);
            if (stream != null)
            {
                using var reader = new StreamReader(stream);
                return Load(reader.ReadToEnd());
            }
        }

        string diskPath = Path.Combine(AppContext.BaseDirectory, "assets", "web", "mascot", "sounds.json");
        if (File.Exists(diskPath)) return Load(File.ReadAllText(diskPath));
        return new MascotSoundMap(new Dictionary<string, MascotSoundRule>());
    }

    public static void Play(string eventName)
    {
        bool easterEgg = false;
        try { easterEgg = AppSettings.Current.MascotEasterEggVoice; } catch { }
        var match = Default.Resolve(eventName, easterEgg, Random.Shared.NextDouble(), Environment.TickCount64);
        if (match.HasValue)
            SoundService.PlayRobot(match.Value.File, match.Value.VolumeScale);
    }

    public (string File, double VolumeScale)? Resolve(string eventName, bool easterEggEnabled, double roll, long nowMs)
    {
        if (string.IsNullOrWhiteSpace(eventName) || !_events.TryGetValue(eventName, out var rule))
            return null;
        if (rule.Files == null || rule.Files.Count == 0)
            return null;
        if (rule.EasterEgg && !easterEggEnabled)
            return null;
        if (roll > rule.Probability)
            return null;

        lock (_gate)
        {
            if (rule.CooldownMs > 0 && _lastPlayedMs.TryGetValue(eventName, out long last) && nowMs - last < rule.CooldownMs)
                return null;
            _lastPlayedMs[eventName] = nowMs;

            int idx;
            if (rule.Alternate)
            {
                _altIndex.TryGetValue(eventName, out idx);
                _altIndex[eventName] = (idx + 1) % rule.Files.Count;
            }
            else
            {
                idx = rule.Files.Count == 1 ? 0 : (int)(roll * rule.Files.Count) % rule.Files.Count;
            }
            return (rule.Files[idx], rule.VolumeScale > 0 ? rule.VolumeScale : 1.0);
        }
    }
}

public sealed class MascotSoundConfig
{
    [JsonPropertyName("events")]
    public Dictionary<string, MascotSoundRule> Events { get; init; } = new();
}

public sealed class MascotSoundRule
{
    [JsonPropertyName("files")]
    public List<string> Files { get; init; } = new();

    [JsonPropertyName("alternate")]
    public bool Alternate { get; init; }

    [JsonPropertyName("probability")]
    public double Probability { get; init; } = 1.0;

    [JsonPropertyName("cooldownMs")]
    public int CooldownMs { get; init; }

    [JsonPropertyName("volumeScale")]
    public double VolumeScale { get; init; } = 1.0;

    [JsonPropertyName("easterEgg")]
    public bool EasterEgg { get; init; }
}
