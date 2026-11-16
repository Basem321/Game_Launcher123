#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RadialLauncher.Infrastructure.Storage
{
    public class AccentCacheEntry
    {
        [JsonPropertyName("hex")]
        public string Hex { get; set; } = "";

        [JsonPropertyName("cachedAtUtc")]
        public DateTime CachedAtUtc { get; set; } = DateTime.UtcNow;
    }

    /// <summary>
    /// Thread-safe storage for game accent colors backed by %APPDATA%\RadialLauncher\accent_cache.json.
    /// Uses a 30-day TTL and atomic file writing.
    /// </summary>
    public class AccentColorStore
    {
        private static readonly TimeSpan CacheTtl = TimeSpan.FromDays(30);
        private static readonly object _fileLock = new();
        private static AccentColorStore? _instance;

        private readonly string _filePath;
        private readonly ConcurrentDictionary<string, AccentCacheEntry> _cache;
        private bool _loaded;

        public static AccentColorStore Instance => _instance ??= new AccentColorStore();

        public AccentColorStore(string? filePath = null)
        {
            _filePath = filePath ?? Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "RadialLauncher", "accent_cache.json");
            _cache = new ConcurrentDictionary<string, AccentCacheEntry>(StringComparer.OrdinalIgnoreCase);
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
                        var data = JsonSerializer.Deserialize<Dictionary<string, AccentCacheEntry>>(json);
                        if (data != null)
                        {
                            DateTime now = DateTime.UtcNow;
                            foreach (var kvp in data)
                            {
                                if (now - kvp.Value.CachedAtUtc <= CacheTtl)
                                {
                                    _cache[kvp.Key] = kvp.Value;
                                }
                            }
                        }
                    }
                }
                catch { }
                _loaded = true;
            }
        }

        public string? TryGet(string uniqueId)
        {
            if (string.IsNullOrWhiteSpace(uniqueId)) return null;
            EnsureLoaded();

            if (_cache.TryGetValue(uniqueId, out var entry))
            {
                if (DateTime.UtcNow - entry.CachedAtUtc <= CacheTtl)
                    return entry.Hex;

                _cache.TryRemove(uniqueId, out _);
            }
            return null;
        }

        public void Set(string uniqueId, string hex)
        {
            if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(hex)) return;
            EnsureLoaded();

            var entry = new AccentCacheEntry
            {
                Hex = hex,
                CachedAtUtc = DateTime.UtcNow
            };

            _cache[uniqueId] = entry;
            Save();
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
                    string json = JsonSerializer.Serialize(_cache, new JsonSerializerOptions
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
}
