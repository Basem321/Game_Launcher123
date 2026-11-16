#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RadialLauncher.Infrastructure.Storage;

public class LaunchHistoryEntry
{
    [JsonPropertyName("uniqueId")]
    public string UniqueId { get; set; } = "";

    [JsonPropertyName("lastLaunchedUtc")]
    public DateTime? LastLaunchedUtc { get; set; }

    [JsonPropertyName("launchCount")]
    public int LaunchCount { get; set; }

    [JsonPropertyName("minutes")]
    public double Minutes { get; set; }
}

/// <summary>
/// Thread-safe storage for game launch history and playtimes backed by %APPDATA%\RadialLauncher\launch_history.json.
/// Writes are atomic via temporary file exchange.
/// </summary>
public class LaunchHistoryStore
{
    private static readonly object _fileLock = new();
    private static LaunchHistoryStore? _instance;

    private readonly string _filePath;
    private readonly ConcurrentDictionary<string, LaunchHistoryEntry> _entries;
    private bool _loaded;

    public static LaunchHistoryStore Instance => _instance ??= new LaunchHistoryStore();

    public LaunchHistoryStore(string? filePath = null)
    {
        _filePath = filePath ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "RadialLauncher", "launch_history.json");
        _entries = new ConcurrentDictionary<string, LaunchHistoryEntry>(StringComparer.OrdinalIgnoreCase);
    }

    private void EnsureLoaded()
    {
        if (_loaded) return;
        lock (_fileLock)
        {
            if (_loaded) return;
            try
            {
                if (File.Exists(_filePath))
                {
                    string json = File.ReadAllText(_filePath);
                    var data = JsonSerializer.Deserialize<Dictionary<string, LaunchHistoryEntry>>(json);
                    if (data != null)
                    {
                        foreach (var kvp in data)
                        {
                            _entries[kvp.Key] = kvp.Value;
                        }
                    }
                }
            }
            catch { }
            _loaded = true;
        }
    }

    public LaunchHistoryEntry? Get(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return null;
        EnsureLoaded();

        if (_entries.TryGetValue(uniqueId, out var entry))
            return entry;

        return null;
    }

    public IReadOnlyDictionary<string, LaunchHistoryEntry> GetAll()
    {
        EnsureLoaded();
        return _entries;
    }

    public void RecordLaunch(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        EnsureLoaded();

        _entries.AddOrUpdate(
            uniqueId,
            id => new LaunchHistoryEntry
            {
                UniqueId = id,
                LastLaunchedUtc = DateTime.UtcNow,
                LaunchCount = 1,
                Minutes = 0
            },
            (id, existing) =>
            {
                existing.LastLaunchedUtc = DateTime.UtcNow;
                existing.LaunchCount++;
                return existing;
            });

        Save();
    }

    public void AddMinutes(string? uniqueId, double minutes)
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || minutes <= 0) return;
        EnsureLoaded();

        _entries.AddOrUpdate(
            uniqueId,
            id => new LaunchHistoryEntry
            {
                UniqueId = id,
                LastLaunchedUtc = DateTime.UtcNow,
                LaunchCount = 1,
                Minutes = minutes
            },
            (id, existing) =>
            {
                existing.Minutes += minutes;
                return existing;
            });

        Save();
    }

    public double GetTotalMinutes(string? uniqueId, string? label = null, string? groupsRoot = null)
    {
        double recorded = 0;
        if (!string.IsNullOrWhiteSpace(uniqueId))
        {
            var entry = Get(uniqueId);
            if (entry != null) recorded = entry.Minutes;
        }

        if (recorded <= 0 && !string.IsNullOrWhiteSpace(label) && !string.IsNullOrWhiteSpace(groupsRoot))
        {
            try
            {
                recorded = PlaytimeTracker.MinutesFor(label, groupsRoot);
            }
            catch { }
        }

        return recorded;
    }

    private void Save()
    {
        lock (_fileLock)
        {
            try
            {
                string? dir = Path.GetDirectoryName(_filePath);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    Directory.CreateDirectory(dir);

                string tempPath = _filePath + ".tmp";
                string json = JsonSerializer.Serialize(_entries, new JsonSerializerOptions
                {
                    WriteIndented = true
                });

                File.WriteAllText(tempPath, json);
                File.Move(tempPath, _filePath, overwrite: true);
            }
            catch { }
        }
    }
}
