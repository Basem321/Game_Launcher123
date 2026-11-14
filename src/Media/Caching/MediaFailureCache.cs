#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json;

namespace RadialLauncher;

public enum MediaFailureKind
{
    NotFound,      // provider answered, but no qualifying match -> cached 7 days
    NetworkError,  // connection / timeout / 5xx -> cached 24 hours
    RateLimited,   // 429 -> cached 24 hours
    InvalidKey,    // 401 / 403 -> cached 24 hours (cleared on key change)
    NotAGame       // Steam AND IGDB both answered "unknown" -> dropped for 30 days
}

/// <summary>
/// Per (UniqueId + source) failure cache. Prevents hammering providers for games
/// that already failed recently. Persisted to %APPDATA%\RadialLauncher\cache_failures.json.
/// Cleared automatically when any API key changes, on "Rescan media", and on "Fix match".
/// </summary>
public static class MediaFailureCache
{
    private sealed class Entry
    {
        public string Kind { get; set; } = nameof(MediaFailureKind.NotFound);
        public DateTime At { get; set; } = DateTime.UtcNow;
    }

    private const int CurrentSchema = 1;
    private static readonly TimeSpan NotFoundTtl = TimeSpan.FromDays(7);
    private static readonly TimeSpan RetryableTtl = TimeSpan.FromHours(24);
    private static readonly TimeSpan NotAGameTtl = TimeSpan.FromDays(30);

    private static readonly object FileLock = new();
    private static readonly ConcurrentDictionary<string, Entry> Entries =
        new(StringComparer.OrdinalIgnoreCase);

    private static readonly string StorePath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "RadialLauncher", "cache_failures.json");

    public static TimeSpan TtlFor(MediaFailureKind kind) => kind switch
    {
        MediaFailureKind.NotFound => NotFoundTtl,
        MediaFailureKind.NotAGame => NotAGameTtl,
        _ => RetryableTtl
    };

    /// <summary>Returns the failure kind currently recorded for (UniqueId, source), or null when none/unknown.</summary>
    public static MediaFailureKind? GetKind(string? uniqueId, string source)
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(source)) return null;
        if (!Entries.TryGetValue(Key(uniqueId, source), out var entry)) return null;
        if (!Enum.TryParse(entry.Kind, out MediaFailureKind kind)) return null;
        if (DateTime.UtcNow - entry.At >= TtlFor(kind))
        {
            Entries.TryRemove(Key(uniqueId, source), out _);
            return null;
        }
        return kind;
    }

    /// <summary>Returns true when this (UniqueId, source) recently failed and should be skipped.</summary>
    public static bool IsBlocked(string? uniqueId, string source, out string reason)
    {
        reason = "";
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(source)) return false;
        string key = Key(uniqueId, source);
        if (!Entries.TryGetValue(key, out var entry)) return false;

        if (!Enum.TryParse(entry.Kind, out MediaFailureKind kind))
            kind = MediaFailureKind.NotFound;

        TimeSpan age = DateTime.UtcNow - entry.At;
        if (age >= TtlFor(kind))
        {
            Entries.TryRemove(key, out _);
            return false;
        }

        reason = $"cached failure ({Describe(kind)}, age {age.TotalHours:0.#}h, retry after " +
                 $"{(TtlFor(kind) - age).TotalHours:0.#}h)";
        return true;
    }

    public static void Record(string? uniqueId, string source, MediaFailureKind kind)
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(source)) return;
        Entries[Key(uniqueId, source)] = new Entry { Kind = kind.ToString(), At = DateTime.UtcNow };
        Save();
    }

    /// <summary>Classifies a provider status/trace message and records it when it is a real failure.
    /// Config skips ("skipped: ...") are never recorded because they change with the key, not the game.</summary>
    public static void RecordFromStatus(string? uniqueId, string source, string? status)
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(status)) return;
        if (status.StartsWith("skipped", StringComparison.OrdinalIgnoreCase)) return;
        if (status.StartsWith("cached result", StringComparison.OrdinalIgnoreCase)) return;
        if (!TryClassify(status, out var classified) || classified == null) return;
        Record(uniqueId, source, classified.Value);
    }

    public static bool TryClassify(string status, out MediaFailureKind? kind)
    {
        kind = null;
        if (string.IsNullOrWhiteSpace(status)) return false;
        string s = status;

        if (s.Contains("invalid key", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("(401)", StringComparison.Ordinal) ||
            s.Contains("(403)", StringComparison.Ordinal) ||
            s.Contains("401/403", StringComparison.OrdinalIgnoreCase))
        {
            kind = MediaFailureKind.InvalidKey;
            return true;
        }
        if (s.Contains("rate limited", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("(429)", StringComparison.Ordinal))
        {
            kind = MediaFailureKind.RateLimited;
            return true;
        }
        if (s.StartsWith("network:", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("network error", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("request failed", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("download failed", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("asset requests failed", StringComparison.OrdinalIgnoreCase))
        {
            kind = MediaFailureKind.NetworkError;
            return true;
        }
        if (s.Contains("no match", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("no verified store result", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("no background returned", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("rejected", StringComparison.OrdinalIgnoreCase) ||
            s.Contains("not found", StringComparison.OrdinalIgnoreCase))
        {
            kind = MediaFailureKind.NotFound;
            return true;
        }
        return false;
    }

    public static string Describe(MediaFailureKind kind) => kind switch
    {
        MediaFailureKind.NotFound => "not found",
        MediaFailureKind.NetworkError => "network error",
        MediaFailureKind.RateLimited => "rate limited (429)",
        MediaFailureKind.InvalidKey => "invalid key (401/403)",
        MediaFailureKind.NotAGame => "not a game",
        _ => kind.ToString()
    };

    /// <summary>Removes every failure entry for one game (all sources).</summary>
    public static void Clear(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        bool changed = false;
        string prefix = uniqueId.Trim() + "|";
        foreach (var key in Entries.Keys)
        {
            if (key.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            {
                changed |= Entries.TryRemove(key, out _);
            }
        }
        if (changed) Save();
    }

    /// <summary>Clears the whole failure cache (key change, global rescan).</summary>
    public static void ClearAll()
    {
        Entries.Clear();
        Save();
    }

    private static string Key(string uniqueId, string source) =>        uniqueId.Trim() + "|" + source.Trim();

    private static void Save()
    {
        lock (FileLock)
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(StorePath)!);
                var snapshot = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
                foreach (var pair in Entries)
                {
                    snapshot[pair.Key] = new Dictionary<string, string>
                    {
                        ["kind"] = pair.Value.Kind,
                        ["at"] = pair.Value.At.ToString("O", CultureInfo.InvariantCulture)
                    };
                }
                var payload = new Dictionary<string, object>
                {
                    ["schema"] = CurrentSchema,
                    ["entries"] = snapshot
                };
                File.WriteAllText(StorePath, JsonSerializer.Serialize(payload,
                    new JsonSerializerOptions { WriteIndented = true }));
            }
            catch { }
        }
    }

    public static void Load()
    {
        lock (FileLock)
        {
            try
            {
                if (!File.Exists(StorePath)) return;
                using var doc = JsonDocument.Parse(File.ReadAllText(StorePath));
                var root = doc.RootElement;
                if (root.TryGetProperty("schema", out var schemaProp) &&
                    schemaProp.TryGetInt32(out int schema) && schema != CurrentSchema)
                    return; // old shape: start clean

                if (!root.TryGetProperty("entries", out var entries) ||
                    entries.ValueKind != JsonValueKind.Object)
                    return;

                foreach (var property in entries.EnumerateObject())
                {
                    DateTime at = DateTime.MinValue;
                    string kind = nameof(MediaFailureKind.NotFound);
                    if (property.Value.ValueKind == JsonValueKind.Object)
                    {
                        if (property.Value.TryGetProperty("at", out var atProp))
                            at = DateTime.TryParse(atProp.GetString(), CultureInfo.InvariantCulture,
                                DateTimeStyles.RoundtripKind, out var parsed) ? parsed : DateTime.MinValue;
                        if (property.Value.TryGetProperty("kind", out var kindProp))
                            kind = kindProp.GetString() ?? kind;
                    }
                    else if (property.Value.ValueKind == JsonValueKind.String)
                    {
                        kind = property.Value.GetString() ?? kind;
                    }
                    if (at == DateTime.MinValue) continue;
                    Entries[property.Name] = new Entry { Kind = kind, At = at };
                }
            }
            catch { }
        }
    }

    static MediaFailureCache() => Load();
}
