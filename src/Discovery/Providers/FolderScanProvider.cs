#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher.Discovery.Providers;

public partial class FolderScanProvider : IGameProvider
{
    public string Name => "FolderScan";

    // ─── Directory names that are never game folders ─────────────────────────
    static readonly HashSet<string> ExcludedDirNames = new(StringComparer.OrdinalIgnoreCase)
    {
        // OS / System / Hardware
        "Windows", "System32", "SysWOW64", "WinSxS", "Boot", "Recovery",
        "PerfLogs", "Drivers", "Temp", "$Recycle.Bin", "$WinREAgent",
        "ProgramData", "MSOCache", "Intel", "AMD", "NVIDIA", "eSupport",
        // Dev / Tools / Compilers
        "node_modules", ".git", ".vs", "bin", "obj", "out", "dist", "build",
        "packages", "__pycache__", ".venv", "venv", "env", "msys64", "vcpkg",
        "Python", "Python313", "Python312", "Python311", "Python310",
        // System / User collections
        "All Users", "Default", "Default User", "Public",
        // Self & generic projects
        "RadialLauncher",
    };

    // ─── Subdirectories inside a game to ignore ──────────────────────────────
    static readonly HashSet<string> ExcludedSubdirs = new(StringComparer.OrdinalIgnoreCase)
    {
        "_redist", "redist", "redistributables", "directx", "vcredist", "dxsetup",
        "_windows 7 fix", "artbookost", "artbook", "ost", "soundtrack", "advguide",
        "erd_artbookost", "easyanticheat", "battleye", "tools", "_internal",
        "crashpad", "logs", "backup", "backup-1", "backup-2", "node_modules", ".git"
    };

    // App exclusions live in data so personal and common desktop shortcuts are not buried in scan logic.
    static readonly HashSet<string> ExcludedShortcutNames = LoadExcludedShortcutNames();

    private sealed class NameFiltersData
    {
        public string[]? ExcludedShortcutNames { get; set; }
    }

    static HashSet<string> LoadExcludedShortcutNames()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "assets", "data", "name_filters.json");
        if (!File.Exists(path))
            path = Path.Combine(Directory.GetCurrentDirectory(), "assets", "data", "name_filters.json");
        try
        {
            if (!File.Exists(path)) return new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var data = JsonSerializer.Deserialize<NameFiltersData>(File.ReadAllText(path));
            return new HashSet<string>(data?.ExcludedShortcutNames ?? Array.Empty<string>(), StringComparer.OrdinalIgnoreCase);
        }
        catch (Exception ex)
        {
            Trace.TraceWarning($"FolderScan name filters could not be loaded ({ex.GetType().Name}).");
            return new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        }
    }

    static bool IsExcludedShortcutName(string name) =>
        ExcludedShortcutNames.Contains(name) || name.EndsWith(" Studio", StringComparison.OrdinalIgnoreCase);

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        var seen  = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        try
        {
            // 1. Scan Desktop roots for shortcuts (.lnk and .url)
            ScanShortcutsInFolder(Environment.GetFolderPath(Environment.SpecialFolder.Desktop), games, seen);
            ScanShortcutsInFolder(Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory), games, seen);

            // 2. Scan folders on Desktop (e.g. Desktop\games or individual game folders)
            ScanDesktopDirectories(games, seen, ct);

            // 3. Scan game container folders on all fixed drives (e.g. C:\Games, D:\Games, D:\SteamLibrary)
            ScanDriveGameContainers(games, seen, ct);

            // 4. Scan common user-level game locations
            ScanUserGameDirectories(games, seen, ct);
        }
        catch { }

        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }

    static bool IsGameContainerName(string name)
    {
        if (string.IsNullOrWhiteSpace(name)) return false;
        return name.Equals("Games", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("Game", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("Gaming", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("SteamLibrary", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("XboxGames", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("PC Games", StringComparison.OrdinalIgnoreCase) ||
               name.Equals("My Games", StringComparison.OrdinalIgnoreCase);
    }

    static bool IsExcludedDir(string name) =>
        string.IsNullOrEmpty(name) ||
        name.StartsWith("$", StringComparison.Ordinal) ||
        name.StartsWith(".", StringComparison.Ordinal) ||
        ExcludedDirNames.Contains(name) ||
        name.StartsWith("RadialLauncher", StringComparison.OrdinalIgnoreCase);
}
