using Microsoft.Win32;
using RadialLauncher.Core.Naming;

namespace RadialLauncher.Discovery.Providers;

public class SteamProvider : IGameProvider
{
    private readonly string _steamPathOverride;

    public SteamProvider(string steamPathOverride = null) => _steamPathOverride = steamPathOverride;

    public string Name => "Steam";

    static readonly string[] FilteredNameParts =
    { "Soundtrack", "Dedicated Server", "SDK", "Steamworks Common", "Steam Linux Runtime",
      "Proton ", "Steamworks Shared", "Redistribut" };

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            string steamPath = _steamPathOverride ?? GetSteamPath();
            if (string.IsNullOrEmpty(steamPath)) return Task.FromResult<IReadOnlyList<DetectedGame>>(games);

            var libraryPaths = GetLibraryFolders(steamPath);
            foreach (var libPath in libraryPaths)
            {
                ct.ThrowIfCancellationRequested();
                var steamapps = Path.Combine(libPath, "steamapps");
                if (!Directory.Exists(steamapps)) continue;
                try
                {
                    foreach (var acf in Directory.GetFiles(steamapps, "appmanifest_*.acf"))
                    {
                        ct.ThrowIfCancellationRequested();
                        try
                        {
                            var game = ParseManifest(acf, steamapps);
                            if (game != null) games.Add(game);
                        }
                        catch { }
                    }
                }
                catch { }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }

    public static string GetSteamPath()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(@"Software\Valve\Steam");
            var val = key?.GetValue("SteamPath") as string;
            if (!string.IsNullOrEmpty(val) && Directory.Exists(val)) return val;
        }
        catch { }
        try
        {
            using var key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\WOW6432Node\Valve\Steam");
            var val = key?.GetValue("InstallPath") as string;
            if (!string.IsNullOrEmpty(val) && Directory.Exists(val)) return val;
        }
        catch { }
        return null;
    }

    public static List<string> GetLibraryFolders(string steamPath)
    {
        var paths = new List<string>();
        AddPathIfValid(paths, steamPath);

        try
        {
            var vdfPath = Path.Combine(steamPath, "steamapps", "libraryfolders.vdf");
            if (!File.Exists(vdfPath)) return paths;
            var text = File.ReadAllText(vdfPath);
            var root = VdfParser.Parse(text);
            var lf = VdfParser.GetSection(root, "libraryfolders") ?? root;
            foreach (var kvp in lf)
            {
                if (kvp.Value is Dictionary<string, object> section)
                {
                    var path = VdfParser.GetString(section, "path");
                    AddPathIfValid(paths, path);
                }
                else if (kvp.Value is string directPath)
                {
                    // In older VDF versions, library folders were stored as direct string values under numeric keys ("1", "2")
                    AddPathIfValid(paths, directPath);
                }
            }
        }
        catch { }
        return paths;
    }

    private static void AddPathIfValid(List<string> paths, string path)
    {
        if (string.IsNullOrWhiteSpace(path)) return;
        try
        {
            path = path.Trim().Trim('"', '\'').Replace('/', '\\');
            if (Directory.Exists(path) && !paths.Any(p => p.Equals(path, StringComparison.OrdinalIgnoreCase)))
            {
                paths.Add(path);
            }
        }
        catch { }
    }

    DetectedGame ParseManifest(string acfPath, string steamappsDir)
    {
        var text = File.ReadAllText(acfPath);
        var dict = VdfParser.Parse(text);
        var appState = VdfParser.GetSection(dict, "AppState") ?? dict;
        var appId = VdfParser.GetString(appState, "appid");
        var name = VdfParser.GetString(appState, "name");
        var installDir = VdfParser.GetString(appState, "installdir");
        var stateFlags = VdfParser.GetString(appState, "StateFlags");
        if (string.IsNullOrEmpty(appId) || string.IsNullOrEmpty(name)) return null;
        foreach (var f in FilteredNameParts)
            if (name.Contains(f, StringComparison.OrdinalIgnoreCase)) return null;
        if (int.TryParse(stateFlags, out int flags) && (flags & 4) == 0) return null;
        var fullInstallDir = !string.IsNullOrEmpty(installDir)
            ? Path.Combine(steamappsDir, "common", installDir) : "";
        if (string.IsNullOrEmpty(fullInstallDir) || !Directory.Exists(fullInstallDir)) return null;
        string exePath = FindPrimaryExecutable(fullInstallDir, name);
        return new DetectedGame(
            Name: NameNormalizer.CleanDisplay(name), Source: "Steam",
            LaunchTarget: $"steam://rungameid/{appId}", LaunchArgs: "",
            InstallDir: fullInstallDir, ExePath: exePath,
            SteamAppId: appId, UniqueId: $"Steam_{appId}");
    }

    private static string FindPrimaryExecutable(string installDir, string gameName)
    {
        var candidates = new List<string>();
        try { candidates.AddRange(Directory.GetFiles(installDir, "*.exe", SearchOption.TopDirectoryOnly)); }
        catch { }

        // Unreal games commonly keep the playable binary under Binaries\Win64.
        // Search only that known location at the install root and one folder below it.
        var binaryDirectories = new List<string>
        {
            Path.Combine(installDir, "Binaries", "Win64"),
        };
        try
        {
            foreach (string subdirectory in Directory.GetDirectories(installDir))
                binaryDirectories.Add(Path.Combine(subdirectory, "Binaries", "Win64"));
        }
        catch { }

        foreach (string binaryDirectory in binaryDirectories.Distinct(StringComparer.OrdinalIgnoreCase))
        {
            try
            {
                if (Directory.Exists(binaryDirectory))
                    candidates.AddRange(Directory.GetFiles(binaryDirectory, "*-Shipping.exe", SearchOption.TopDirectoryOnly));
            }
            catch { }
        }

        return ExecutableClassifier.SelectPrimaryExecutable(
            candidates,
            gameName,
            path => new FileInfo(path).Length) ?? string.Empty;
    }
}
