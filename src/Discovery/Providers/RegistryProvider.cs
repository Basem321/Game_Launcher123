using Microsoft.Win32;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery.Providers;

public class RegistryProvider : IGameProvider
{
    public string Name => "Registry";

    // Known game publishers whitelist/heuristic
    static readonly string[] KnownGamePublishers =
    {
        "Electronic Arts", "EA", "Ubisoft", "Bethesda", "CD Projekt", "Rockstar Games", "2K",
        "Activision", "Blizzard", "Capcom", "Bandai Namco", "Square Enix", "SEGA", "Warner Bros",
        "Sony Interactive", "PlayStation", "Xbox Game Studios", "Microsoft Studios",
        "Epic Games", "Riot Games", "Valve", "FromSoftware", "GOG", "Paradox", "Techland",
        "Remedy", "Focus Home", "Focus Entertainment", "Deep Silver", "THQ Nordic",
        "Krafton", "miHoYo", "HoYoverse", "Mojang", "Devolver Digital",
        "Koei Tecmo", "Konami", "IO Interactive", "Bungie", "Crytek", "Gearbox",
        "Obsidian", "Respawn", "BioWare", "Naughty Dog", "Insomniac", "Santa Monica",
        "Lucasfilm", "LucasArts", "THQ", "Atari", "Telltale"
    };

    static readonly string[] GameKeywords =
    {
        "Game", "Edition", "Remastered", "Launcher", "Player"
    };

    static readonly string[] ExcludedNameParts =
    {
        "Driver", "Runtime", "Redistributable", "Visual C++", "DirectX", ".NET",
        "SDK", "Update for", "Hotfix", "Service Pack", "Security Update",
        "Graphics", "Intel(R)", "Realtek", "Audio", "Chipset", "Framework Service",
        "McAfee", "Antivirus", "Vanguard", "Git", "WinRAR", "7-Zip"
    };

    static readonly HashSet<string> ExcludedLaunchers = new(StringComparer.OrdinalIgnoreCase)
    {
        "Steam", "Riot Client", "Epic Games Launcher", "Battle.net", "EA", "EA Desktop",
        "Ubisoft Connect", "GOG GALAXY", "Origin", "Riot Vanguard"
    };

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        // HKLM, HKLM WOW64, HKCU
        var searchRoots = new (RegistryKey root, string subKey)[]
        {
            (Registry.LocalMachine, @"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
            (Registry.LocalMachine, @"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
            (Registry.CurrentUser, @"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
        };

        foreach (var (rootKey, path) in searchRoots)
        {
            try
            {
                using var key = rootKey.OpenSubKey(path);
                if (key == null) continue;

                foreach (var subName in key.GetSubKeyNames())
                {
                    ct.ThrowIfCancellationRequested();
                    try
                    {
                        using var sub = key.OpenSubKey(subName);
                        if (sub == null) continue;

                        // Skip system components
                        var sysComponent = sub.GetValue("SystemComponent");
                        if (sysComponent is int sc && sc == 1) continue;

                        var name = sub.GetValue("DisplayName") as string;
                        if (string.IsNullOrWhiteSpace(name)) continue;
                        if (ExcludedLaunchers.Contains(name.Trim())) continue;

                        // Check exclusions
                        bool excluded = false;
                        foreach (var ex in ExcludedNameParts)
                        {
                            if (name.Contains(ex, StringComparison.OrdinalIgnoreCase))
                            {
                                excluded = true;
                                break;
                            }
                        }
                        if (excluded) continue;

                        var publisher = (sub.GetValue("Publisher") as string ?? "").Trim();
                        var installDir = (sub.GetValue("InstallLocation") as string ?? "").Trim();
                        var displayIcon = (sub.GetValue("DisplayIcon") as string ?? "").Trim();

                        // Match game criteria: publisher match OR game keyword OR installed in games path
                        bool isGame = false;
                        foreach (var pub in KnownGamePublishers)
                        {
                            if (publisher.Contains(pub, StringComparison.OrdinalIgnoreCase))
                            {
                                isGame = true;
                                break;
                            }
                        }

                        if (!isGame)
                        {
                            foreach (var kw in GameKeywords)
                            {
                                if (name.Contains(kw, StringComparison.OrdinalIgnoreCase))
                                {
                                    isGame = true;
                                    break;
                                }
                            }
                        }

                        if (!isGame && !string.IsNullOrEmpty(installDir))
                        {
                            var normDir = installDir.ToLowerInvariant();
                            if (normDir.Contains(@"\games\") || normDir.Contains(@"\steamapps\") ||
                                normDir.Contains(@"\epic games\") || normDir.Contains(@"\.minecraft\"))
                            {
                                isGame = true;
                            }
                        }

                        if (!isGame) continue;

                        // Resolve launch target and exe
                        string exePath = "";
                        if (!string.IsNullOrEmpty(displayIcon))
                        {
                            // DisplayIcon might be "C:\path\game.exe,0"
                            var cleanIcon = displayIcon.Split(',')[0].Trim('"', ' ');
                            if (cleanIcon.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && File.Exists(cleanIcon))
                            {
                                exePath = cleanIcon;
                            }
                        }

                        if (string.IsNullOrEmpty(exePath) && !string.IsNullOrEmpty(installDir) && Directory.Exists(installDir))
                        {
                            try
                            {
                                var exes = Directory.GetFiles(installDir, "*.exe", SearchOption.TopDirectoryOnly);
                                if (exes.Length > 0) exePath = exes[0];
                            }
                            catch { }
                        }

                        if (string.IsNullOrEmpty(exePath)) continue;

                        var exeName = Path.GetFileName(exePath).ToLowerInvariant();
                        if (exeName.Contains("unins") || exeName.Contains("uninstall") ||
                            exeName.Contains("crashhandler") || exeName.Contains("crash_report") ||
                            exeName.Contains("installer"))
                            continue;

                        var uid = $"Reg_{NameNormalizer.Normalize(name)}";
                        if (!seen.Add(uid)) continue;

                        games.Add(new DetectedGame(
                            Name: NameNormalizer.CleanDisplay(name),
                            Source: "Registry",
                            LaunchTarget: exePath,
                            LaunchArgs: "",
                            InstallDir: !string.IsNullOrEmpty(installDir) ? installDir : Path.GetDirectoryName(exePath) ?? "",
                            ExePath: exePath,
                            SteamAppId: "",
                            UniqueId: uid
                        ) { RawName = name });
                    }
                    catch { }
                }
            }
            catch { }
        }

        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }
}
