using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery.Providers;

public class BattleNetProvider : IGameProvider
{
    public string Name => "Battle.net";

    // Known Battle.net product UIDs → display names
    static readonly Dictionary<string, string> KnownProducts = new(StringComparer.OrdinalIgnoreCase)
    {
        ["wow"] = "World of Warcraft", ["d3"] = "Diablo III", ["fen"] = "Diablo IV",
        ["hero"] = "Heroes of the Storm", ["pro"] = "Overwatch 2", ["s2"] = "StarCraft II",
        ["w3"] = "Warcraft III: Reforged", ["hsb"] = "Hearthstone", ["osi"] = "Diablo II: Resurrected",
        ["viper"] = "Call of Duty", ["odin"] = "Call of Duty: MW2", ["lazr"] = "Call of Duty: MW3",
        ["anbs"] = "Diablo Immortal", ["rtro"] = "Blizzard Arcade Collection",
        ["fore"] = "Call of Duty: Black Ops 6", ["wlby"] = "Crash Bandicoot 4",
    };

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        var seenDirs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        try
        {
            var configPath = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "Battle.net", "Battle.net.config");

            // 1. Read config JSON for product installs
            if (File.Exists(configPath))
            {
                try
                {
                    var json = File.ReadAllText(configPath);
                    using var doc = JsonDocument.Parse(json);
                    var root = doc.RootElement;

                    if (root.TryGetProperty("Games", out var gamesProp) && gamesProp.ValueKind == JsonValueKind.Object)
                    {
                        foreach (var prop in gamesProp.EnumerateObject())
                        {
                            ct.ThrowIfCancellationRequested();
                            string uid = prop.Name;
                            string installPath = null;

                            if (prop.Value.TryGetProperty("InstallPath", out var ipProp))
                                installPath = ipProp.GetString();
                            else if (prop.Value.TryGetProperty("install_path", out var ipProp2))
                                installPath = ipProp2.GetString();

                            if (string.IsNullOrEmpty(installPath) || !Directory.Exists(installPath)) continue;

                            string gameName = KnownProducts.TryGetValue(uid, out var kn) ? kn : Path.GetFileName(installPath.TrimEnd('\\', '/'));
                            string exePath = FindGameExecutable(installPath);

                            games.Add(new DetectedGame(
                                Name: NameNormalizer.CleanDisplay(gameName),
                                Source: "Battle.net",
                                LaunchTarget: $"battlenet://{uid}",
                                LaunchArgs: "",
                                InstallDir: installPath,
                                ExePath: exePath ?? "",
                                SteamAppId: "",
                                UniqueId: $"BNet_{uid}"
                            ));
                            seenDirs.Add(installPath);
                        }
                    }
                }
                catch { }
            }

            // 2. Fallback: scan common Blizzard and Battle.net install locations across all drives
            var blizzDirs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            blizzDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Blizzard Entertainment"));
            blizzDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Blizzard Entertainment"));
            blizzDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Battle.net"));
            blizzDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Battle.net"));
            foreach (var d in DriveHelper.FindFolderOnAllDrives("Blizzard Entertainment")) blizzDirs.Add(d);

            foreach (var blizz in blizzDirs)
            {
                if (!Directory.Exists(blizz)) continue;
                try
                {
                    foreach (var gameDir in Directory.GetDirectories(blizz))
                    {
                        ct.ThrowIfCancellationRequested();
                        if (seenDirs.Contains(gameDir)) continue;

                        var dirName = Path.GetFileName(gameDir);
                        if (string.IsNullOrEmpty(dirName)) continue;
                        if (dirName.Equals("Battle.net", StringComparison.OrdinalIgnoreCase) ||
                            dirName.Equals("Agent", StringComparison.OrdinalIgnoreCase)) continue;

                        string exePath = FindGameExecutable(gameDir);
                        if (string.IsNullOrEmpty(exePath)) continue;

                        // Try to find matching known product UID
                        string matchedUid = null;
                        foreach (var kvp in KnownProducts)
                        {
                            if (dirName.IndexOf(kvp.Value, StringComparison.OrdinalIgnoreCase) >= 0 ||
                                kvp.Value.IndexOf(dirName, StringComparison.OrdinalIgnoreCase) >= 0)
                            {
                                matchedUid = kvp.Key;
                                break;
                            }
                        }

                        string launchTarget = !string.IsNullOrEmpty(matchedUid)
                            ? $"battlenet://{matchedUid}"
                            : exePath;

                        string uniqueId = !string.IsNullOrEmpty(matchedUid)
                            ? $"BNet_{matchedUid}"
                            : $"BNet_{NameNormalizer.Normalize(dirName)}";

                        games.Add(new DetectedGame(
                            Name: NameNormalizer.CleanDisplay(dirName),
                            Source: "Battle.net",
                            LaunchTarget: launchTarget,
                            LaunchArgs: "",
                            InstallDir: gameDir,
                            ExePath: exePath,
                            SteamAppId: "",
                            UniqueId: uniqueId));
                        seenDirs.Add(gameDir);
                    }
                }
                catch { }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }

    private static string FindGameExecutable(string dir)
    {
        if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;
        try
        {
            var exes = Directory.GetFiles(dir, "*.exe", SearchOption.TopDirectoryOnly)
                .Where(e => !Config.IsHelperExecutable(e))
                .ToList();

            if (exes.Count > 0)
            {
                string dirName = Path.GetFileName(dir).ToLowerInvariant();
                var match = exes.FirstOrDefault(e => Path.GetFileNameWithoutExtension(e).ToLowerInvariant().Contains(dirName));
                return match ?? exes[0];
            }

            // Check 1 subfolder deep (e.g. _retail_, Game, bin, x64)
            foreach (var sub in Directory.GetDirectories(dir))
            {
                var subExes = Directory.GetFiles(sub, "*.exe", SearchOption.TopDirectoryOnly)
                    .Where(e => !Config.IsHelperExecutable(e))
                    .ToList();
                if (subExes.Count > 0) return subExes[0];
            }
        }
        catch { }
        return null;
    }
}

