#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery.Providers;

public class FolderScanProvider : IGameProvider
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
        "RadialLauncher", "RadialLauncher-fixed2", "Basem's files",
    };

    // ─── Subdirectories inside a game to ignore ──────────────────────────────
    static readonly HashSet<string> ExcludedSubdirs = new(StringComparer.OrdinalIgnoreCase)
    {
        "_redist", "redist", "redistributables", "directx", "vcredist", "dxsetup",
        "_windows 7 fix", "artbookost", "artbook", "ost", "soundtrack", "advguide",
        "erd_artbookost", "easyanticheat", "battleye", "tools", "_internal",
        "crashpad", "logs", "backup", "backup-1", "backup-2", "node_modules", ".git"
    };

    // ─── Executable keywords to skip (installers, redistributables, tools) ───
    static readonly string[] HelperExeKeywords = new[]
    {
        "unins", "setup", "install", "redist", "crash", "vcredist", "dxsetup",
        "dxwebsetup", "quicksfv", "language", "selector", "changer",
        "start_protected_game", "easyanticheat", "unitycrashhandler", "patch",
        "update", "config", "repair", "crashpad", "report", "bugreport"
    };

    // ─── Non-game apps to skip for desktop shortcuts ─────────────────────────
    static readonly HashSet<string> ExcludedShortcutNames = new(StringComparer.OrdinalIgnoreCase)
    {
        "Antigravity", "Antigravity IDE", "Visual Studio", "Visual Studio Code",
        "Visual Studio 2022", "Cursor", "Flowgorithm", "NetMod",
        "Google Chrome", "Microsoft Edge", "Personal - Edge",
        "Telegram", "Discord", "Internet Download Manager", "OBS Studio",
        "OpenCode", "Firefox", "Opera", "Brave", "Spotify",
        "VLC media player", "7-Zip", "WinRAR", "Notepad++", "Paint",
        "Calculator", "Snipping Tool", "PowerShell", "Terminal", "Command Prompt",
        "Steam", "Epic Games Launcher", "Riot Client", "Battle.net",
        "EA", "Ubisoft Connect", "GOG GALAXY",
    };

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

    // ─── Scan Desktop Subdirectories ─────────────────────────────────────────
    void ScanDesktopDirectories(List<DetectedGame> games, HashSet<string> seen, CancellationToken ct)
    {
        var desktops = new[]
        {
            Environment.GetFolderPath(Environment.SpecialFolder.Desktop),
            Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory),
        };

        foreach (var desktop in desktops)
        {
            if (string.IsNullOrEmpty(desktop) || !Directory.Exists(desktop)) continue;
            try
            {
                foreach (var dir in Directory.GetDirectories(desktop))
                {
                    ct.ThrowIfCancellationRequested();
                    string dirName = Path.GetFileName(dir);
                    if (IsExcludedDir(dirName)) continue;

                    if (IsGameContainerName(dirName))
                    {
                        // Folder like "Desktop\games" or "Desktop\Games"
                        ScanContainerFolder(dir, games, seen, ct);
                    }
                    else
                    {
                        // Check if this folder itself is a single game directly on Desktop
                        DetectGameFromFolder(dir, games, seen);
                    }
                }
            }
            catch (OperationCanceledException) { throw; }
            catch { }
        }
    }

    // ─── Scan Game Containers on Drive Roots ─────────────────────────────────
    void ScanDriveGameContainers(List<DetectedGame> games, HashSet<string> seen, CancellationToken ct)
    {
        foreach (var root in DriveHelper.GetFixedDriveRoots())
        {
            ct.ThrowIfCancellationRequested();
            try
            {
                foreach (var dir in Directory.GetDirectories(root))
                {
                    ct.ThrowIfCancellationRequested();
                    string name = Path.GetFileName(dir);
                    if (IsExcludedDir(name)) continue;

                    // Only look at folders indicating games (e.g. "Games", "Riot Games", "XboxGames", "Gaming")
                    if (IsGameContainerName(name))
                    {
                        ScanContainerFolder(dir, games, seen, ct);
                    }
                }
            }
            catch (OperationCanceledException) { throw; }
            catch { }
        }
    }

    // ─── Scan User Profile Game Locations ────────────────────────────────────
    void ScanUserGameDirectories(List<DetectedGame> games, HashSet<string> seen, CancellationToken ct)
    {
        var profile = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        var localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);

        var candidateRoots = new[]
        {
            Path.Combine(profile, "Games"),
            Path.Combine(profile, "Saved Games"),
            Path.Combine(profile, "Documents", "My Games"),
            Path.Combine(localApp, "Games"),
        };

        foreach (var root in candidateRoots)
        {
            ct.ThrowIfCancellationRequested();
            if (!Directory.Exists(root)) continue;
            ScanContainerFolder(root, games, seen, ct);
        }
    }

    // ─── Scan a Game Container (e.g. Desktop\games) ──────────────────────────
    void ScanContainerFolder(string containerDir, List<DetectedGame> games, HashSet<string> seen, CancellationToken ct)
    {
        if (!Directory.Exists(containerDir)) return;
        try
        {
            // 1. Scan shortcuts directly inside the container (.url and .lnk)
            ScanShortcutsInFolder(containerDir, games, seen);

            // 2. Scan every subfolder as a game
            foreach (var sub in Directory.GetDirectories(containerDir))
            {
                ct.ThrowIfCancellationRequested();
                string subName = Path.GetFileName(sub);
                if (IsExcludedDir(subName)) continue;

                DetectGameFromFolder(sub, games, seen);
            }
        }
        catch (OperationCanceledException) { throw; }
        catch { }
    }

    // ─── Detect a single game from a dedicated game folder ────────────────────
    void DetectGameFromFolder(string folder, List<DetectedGame> games, HashSet<string> seen)
    {
        try
        {
            string rawName = Path.GetFileName(folder);
            if (string.IsNullOrWhiteSpace(rawName) || IsExcludedDir(rawName)) return;

            // Gather candidate executables (root + direct subfolders)
            var candidates = FindGameExecutables(folder);
            if (candidates.Count == 0) return;

            string? bestExe = PickBestExecutable(rawName, candidates);
            if (string.IsNullOrEmpty(bestExe)) return;

            // The folder name is the raw title, but only trust it as the search/display name
            // when it passes sanity (no version-hex, GUID, hex, digits, generic words).
            string rawCandidate = NameCleaner.Clean(rawName);
            string? saneSource = TitleSanity.IsSaneName(rawName) ? rawName : null;
            if (saneSource == null && !string.IsNullOrEmpty(bestExe))
            {
                // Climb: exe metadata (ProductName -> FileDescription), then parent folders.
                try
                {
                    var vi = FileVersionInfo.GetVersionInfo(bestExe);
                    saneSource = TitleSanity.FirstSane(vi.ProductName, vi.FileDescription);
                }
                catch { }
                if (saneSource == null)
                {
                    var di = new DirectoryInfo(folder);
                    while (saneSource == null && di.Parent != null)
                    {
                        di = di.Parent;
                        if (!TitleSanity.IsSaneName(di.Name)) continue;
                        saneSource = di.Name;
                    }
                }
            }
            if (string.IsNullOrWhiteSpace(saneSource) && TitleSanity.IsSaneName(rawCandidate))
                saneSource = rawCandidate;

            string displayName = !string.IsNullOrWhiteSpace(saneSource)
                ? NameCleaner.Clean(saneSource)
                : (string.IsNullOrWhiteSpace(rawCandidate) ? rawName : rawCandidate);
            if (string.IsNullOrWhiteSpace(displayName)) displayName = rawName;

            var uid = $"FS_{NameNormalizer.Normalize(displayName)}";
            if (!seen.Add(uid)) return;

            games.Add(new DetectedGame(
                Name: displayName,
                Source: "FolderScan",
                LaunchTarget: bestExe,
                LaunchArgs: "",
                InstallDir: folder,
                ExePath: bestExe,
                SteamAppId: "",
                UniqueId: uid
            ) { RawName = rawName });
        }
        catch { }
    }

    // ─── Find candidate executables (root + 1-2 subfolder levels) ─────────────
    List<string> FindGameExecutables(string folder)
    {
        var result = new List<string>();

        // 1. Top-level .exe files
        try
        {
            result.AddRange(Directory.GetFiles(folder, "*.exe", SearchOption.TopDirectoryOnly));
        }
        catch { }

        // 2. Direct subdirectories (e.g. "Game\", "bbport-windows\", "bin\")
        try
        {
            foreach (var sub in Directory.GetDirectories(folder))
            {
                string subName = Path.GetFileName(sub);
                if (ExcludedSubdirs.Contains(subName) || IsExcludedDir(subName)) continue;

                try
                {
                    result.AddRange(Directory.GetFiles(sub, "*.exe", SearchOption.TopDirectoryOnly));
                }
                catch { }

                // Check 1 more level down if needed (e.g. Game\bin\)
                try
                {
                    foreach (var sub2 in Directory.GetDirectories(sub))
                    {
                        string sub2Name = Path.GetFileName(sub2);
                        if (ExcludedSubdirs.Contains(sub2Name) || IsExcludedDir(sub2Name)) continue;
                        result.AddRange(Directory.GetFiles(sub2, "*.exe", SearchOption.TopDirectoryOnly));
                    }
                }
                catch { }
            }
        }
        catch { }

        return result;
    }

    // ─── Pick the most likely main game executable ───────────────────────────
    string? PickBestExecutable(string folderName, List<string> candidates)
    {
        // 1. Filter out known helpers/installers/crash handlers
        var filtered = candidates.Where(c =>
        {
            string baseName = Path.GetFileNameWithoutExtension(c).ToLowerInvariant();
            return !HelperExeKeywords.Any(k => baseName.Contains(k));
        }).ToList();

        if (filtered.Count == 0) filtered = candidates;

        // 2. Check for name match with folder
        string normFolder = NormalizeForMatching(folderName);
        var match = filtered.FirstOrDefault(c =>
        {
            string normExe = NormalizeForMatching(Path.GetFileNameWithoutExtension(c));
            return normFolder.Contains(normExe) || normExe.Contains(normFolder);
        });

        if (!string.IsNullOrEmpty(match))
            return match;

        // 3. Prefer an executable with "play" or "launcher" in its name if present
        var launcherMatch = filtered.FirstOrDefault(c =>
        {
            string lower = Path.GetFileNameWithoutExtension(c).ToLowerInvariant();
            return lower.StartsWith("play") || lower.Contains("launcher");
        });
        if (!string.IsNullOrEmpty(launcherMatch))
            return launcherMatch;

        // 4. Otherwise pick the largest .exe by file size
        return filtered.OrderByDescending(c =>
        {
            try { return new FileInfo(c).Length; }
            catch { return 0L; }
        }).FirstOrDefault();
    }

    static string NormalizeForMatching(string s)
    {
        if (string.IsNullOrEmpty(s)) return "";
        return new string(s.Where(char.IsLetterOrDigit).ToArray()).ToLowerInvariant();
    }

    // ─── Scan Shortcuts in a folder (.lnk and .url) ───────────────────────────
    void ScanShortcutsInFolder(string folder, List<DetectedGame> games, HashSet<string> seen)
    {
        if (string.IsNullOrEmpty(folder) || !Directory.Exists(folder)) return;

        // .lnk shortcuts
        try
        {
            foreach (var lnk in Directory.GetFiles(folder, "*.lnk"))
            {
                try
                {
                    var name = Path.GetFileNameWithoutExtension(lnk);
                    if (string.IsNullOrEmpty(name) || IsExcludedShortcutName(name)) continue;

                    string cleanName = NameCleaner.Clean(name);
                    if (string.IsNullOrWhiteSpace(cleanName)) cleanName = name;

                    var uid = $"LNK_{NameNormalizer.Normalize(cleanName)}";
                    if (!seen.Add(uid)) continue;

                    string target = Config.ShortcutTarget(lnk);
                    string exePath = "";
                    string installDir = "";
                    if (!string.IsNullOrEmpty(target) && File.Exists(target))
                    {
                        if (target.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                        {
                            exePath = target;
                            installDir = Path.GetDirectoryName(target) ?? "";
                        }
                    }

                    games.Add(new DetectedGame(
                        Name: cleanName,
                        Source: "FolderScan",
                        LaunchTarget: lnk,
                        LaunchArgs: "",
                        InstallDir: installDir,
                        ExePath: exePath,
                        SteamAppId: "",
                        UniqueId: uid
                    ) { RawName = name });
                }
                catch { }
            }
        }
        catch { }

        // .url Internet Shortcuts (e.g. Steam shortcuts like "Fart Together Demo.url")
        try
        {
            foreach (var urlFile in Directory.GetFiles(folder, "*.url"))
            {
                try
                {
                    string name = Path.GetFileNameWithoutExtension(urlFile);
                    if (string.IsNullOrEmpty(name) || IsExcludedShortcutName(name)) continue;

                    string[] lines = File.ReadAllLines(urlFile);
                    string targetUrl = "";
                    string iconFile = "";
                    foreach (var line in lines)
                    {
                        var trimmed = line.Trim();
                        if (trimmed.StartsWith("URL=", StringComparison.OrdinalIgnoreCase))
                            targetUrl = trimmed.Substring(4).Trim();
                        else if (trimmed.StartsWith("IconFile=", StringComparison.OrdinalIgnoreCase))
                            iconFile = trimmed.Substring(9).Trim();
                    }

                    if (string.IsNullOrEmpty(targetUrl)) continue;

                    string cleanName = NameCleaner.Clean(name);
                    if (string.IsNullOrWhiteSpace(cleanName)) cleanName = name;

                    string appId = "";
                    if (targetUrl.StartsWith("steam://rungameid/", StringComparison.OrdinalIgnoreCase))
                    {
                        appId = targetUrl.Substring("steam://rungameid/".Length).Trim().TrimEnd('/');
                    }

                    string uid = !string.IsNullOrEmpty(appId)
                        ? $"Steam_{appId}"
                        : $"URL_{NameNormalizer.Normalize(cleanName)}";

                    if (!seen.Add(uid)) continue;

                    games.Add(new DetectedGame(
                        Name: cleanName,
                        Source: "FolderScan",
                        LaunchTarget: targetUrl,
                        LaunchArgs: "",
                        InstallDir: "", // .url internet shortcuts do not have an installation directory
                        ExePath: !string.IsNullOrEmpty(iconFile) && File.Exists(iconFile) ? iconFile : "",
                        SteamAppId: appId,
                        UniqueId: uid
                    ) { RawName = name });
                }
                catch { }
            }
        }
        catch { }
    }

    static bool IsGameContainerName(string name)
    {
        if (string.IsNullOrWhiteSpace(name)) return false;
        string lower = name.ToLowerInvariant();
        return lower == "games" ||
               lower == "game" ||
               lower.Contains("games") ||
               lower.Contains("gaming") ||
               lower == "steamlibrary";
    }

    static bool IsExcludedDir(string name) =>
        string.IsNullOrEmpty(name) ||
        name.StartsWith("$", StringComparison.Ordinal) ||
        name.StartsWith(".", StringComparison.Ordinal) ||
        ExcludedDirNames.Contains(name);
}
