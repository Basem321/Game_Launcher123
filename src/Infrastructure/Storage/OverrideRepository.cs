#nullable enable
using System;
using System.Collections.Concurrent;
using System.IO;
using System.Text.Json;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>
/// Thread-safe repository managing user match overrides stored in %APPDATA%\RadialLauncher\overrides.json.
/// </summary>
public class OverrideRepository : IOverrideRepository
{
    private static OverrideRepository? _default;
    public static OverrideRepository Default => _default ??= new OverrideRepository();

    private readonly object _fileLock = new();
    private readonly string _storePath;
    private readonly ConcurrentDictionary<string, OverrideEntry> _overrides = new(StringComparer.OrdinalIgnoreCase);
    private bool _loaded;

    public OverrideRepository(string? storePath = null)
    {
        _storePath = storePath ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "RadialLauncher", "overrides.json");
    }

    private void EnsureLoaded()
    {
        if (_loaded) return;
        lock (_fileLock)
        {
            if (_loaded) return;
            Load();
            _loaded = true;
        }
    }

    private void Load()
    {
        try
        {
            if (File.Exists(_storePath))
            {
                string json = File.ReadAllText(_storePath);
                using var doc = JsonDocument.Parse(json);
                foreach (var prop in doc.RootElement.EnumerateObject())
                {
                    if (prop.Value.ValueKind == JsonValueKind.String)
                    {
                        _overrides[prop.Name] = new OverrideEntry { AppId = prop.Value.GetString() ?? "" };
                    }
                    else if (prop.Value.ValueKind == JsonValueKind.Object)
                    {
                        string appId = prop.Value.TryGetProperty("AppId", out var a) ? a.GetString() ?? "" : "";
                        string name = prop.Value.TryGetProperty("DisplayName", out var d) ? d.GetString() ?? "" : "";
                        string igdbId = prop.Value.TryGetProperty("IgdbGameId", out var i) ? i.GetString() ?? "" : "";
                        string sgdbId = prop.Value.TryGetProperty("SteamGridDbGameId", out var s) ? s.GetString() ?? "" : "";
                        _overrides[prop.Name] = new OverrideEntry
                        {
                            AppId = appId,
                            DisplayName = name,
                            IgdbGameId = igdbId,
                            SteamGridDbGameId = sgdbId
                        };
                    }
                }
            }
        }
        catch { }
    }

    private void Save()
    {
        lock (_fileLock)
        {
            try
            {
                string? dir = Path.GetDirectoryName(_storePath);
                if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
                string json = JsonSerializer.Serialize(_overrides, new JsonSerializerOptions { WriteIndented = true });
                File.WriteAllText(_storePath, json);
            }
            catch { }
        }
    }

    public OverrideEntry? TryGetOverride(string uniqueId)
    {
        EnsureLoaded();
        return !string.IsNullOrWhiteSpace(uniqueId) &&
               _overrides.TryGetValue(uniqueId, out var entry) &&
               (!string.IsNullOrWhiteSpace(entry.AppId) ||
                !string.IsNullOrWhiteSpace(entry.IgdbGameId) ||
                !string.IsNullOrWhiteSpace(entry.SteamGridDbGameId))
            ? entry
            : null;
    }

    public void SetOverride(string uniqueId, OverrideEntry entry)
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || entry == null) return;
        EnsureLoaded();
        _overrides[uniqueId] = entry;
        Save();
    }

    public void SetOverride(string uniqueId, string appId, string displayName = "")
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(appId)) return;
        string cleanAppId = appId.Trim();
        if (!long.TryParse(cleanAppId, out long numericId) || numericId <= 0) return;
        if (string.Equals(cleanAppId, "480", StringComparison.Ordinal)) return;

        EnsureLoaded();
        _overrides[uniqueId] = new OverrideEntry
        {
            AppId = cleanAppId,
            DisplayName = !string.IsNullOrWhiteSpace(displayName) ? displayName.Trim() : ""
        };
        Save();
    }

    public void SetMediaOverride(string uniqueId, string? igdbGameId, string? steamGridDbGameId, string displayName = "")
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        if (string.IsNullOrWhiteSpace(igdbGameId) && string.IsNullOrWhiteSpace(steamGridDbGameId)) return;

        EnsureLoaded();
        var entry = _overrides.TryGetValue(uniqueId, out var existing)
            ? existing
            : new OverrideEntry();
        if (!string.IsNullOrWhiteSpace(igdbGameId)) entry.IgdbGameId = igdbGameId.Trim();
        if (!string.IsNullOrWhiteSpace(steamGridDbGameId)) entry.SteamGridDbGameId = steamGridDbGameId.Trim();
        if (!string.IsNullOrWhiteSpace(displayName)) entry.DisplayName = displayName.Trim();
        _overrides[uniqueId] = entry;
        Save();
    }

    public void RemoveOverride(string uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        EnsureLoaded();
        if (_overrides.TryRemove(uniqueId, out _))
        {
            Save();
        }
    }
}
