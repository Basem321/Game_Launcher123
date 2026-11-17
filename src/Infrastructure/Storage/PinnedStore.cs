#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Text.Json;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>
/// Thread-safe storage for pinned games backed by %APPDATA%\RadialLauncher\pins.json.
/// Writes are atomic via temporary file exchange.
/// </summary>
public class PinnedStore
{
    private static readonly object _fileLock = new();
    private static PinnedStore? _instance;

    private readonly string _filePath;
    private readonly HashSet<string> _pinned;
    private bool _loaded;

    public static PinnedStore Instance => _instance ??= new PinnedStore();

    public PinnedStore(string? filePath = null)
    {
        _filePath = filePath ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "RadialLauncher", "pins.json");
        _pinned = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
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
                    var list = JsonSerializer.Deserialize<List<string>>(json);
                    if (list != null)
                    {
                        foreach (var id in list)
                        {
                            if (!string.IsNullOrWhiteSpace(id))
                                _pinned.Add(id.Trim());
                        }
                    }
                }
            }
            catch { }
            _loaded = true;
        }
    }

    public bool IsPinned(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return false;
        EnsureLoaded();

        lock (_fileLock)
        {
            return _pinned.Contains(uniqueId.Trim());
        }
    }

    public void Pin(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        EnsureLoaded();

        lock (_fileLock)
        {
            if (_pinned.Add(uniqueId.Trim()))
            {
                Save();
            }
        }
    }

    public void Unpin(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        EnsureLoaded();

        lock (_fileLock)
        {
            if (_pinned.Remove(uniqueId.Trim()))
            {
                Save();
            }
        }
    }

    public bool TogglePin(string? uniqueId)
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return false;
        EnsureLoaded();

        lock (_fileLock)
        {
            string id = uniqueId.Trim();
            bool newState;
            if (_pinned.Contains(id))
            {
                _pinned.Remove(id);
                newState = false;
            }
            else
            {
                _pinned.Add(id);
                newState = true;
            }

            Save();
            return newState;
        }
    }

    public HashSet<string> GetAllPinned()
    {
        EnsureLoaded();
        lock (_fileLock)
        {
            return new HashSet<string>(_pinned, StringComparer.OrdinalIgnoreCase);
        }
    }

    private void Save()
    {
        try
        {
            string? dir = Path.GetDirectoryName(_filePath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                Directory.CreateDirectory(dir);

            string tempPath = _filePath + ".tmp";
            string json = JsonSerializer.Serialize(_pinned, new JsonSerializerOptions
            {
                WriteIndented = true
            });

            File.WriteAllText(tempPath, json);
            File.Move(tempPath, _filePath, overwrite: true);
        }
        catch { }
    }
}
