#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using RadialLauncher.Core.Models;
using RadialLauncher.Infrastructure.Windows;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>Loads radial wheel configurations from JSON, directories, or auto-discovered game libraries.</summary>
public static class WheelConfigLoader
{
    private static readonly string[] LaunchableExtensions =
        { ".lnk", ".exe", ".url", ".bat", ".cmd", ".msc" };

    public static string GroupsRoot =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Game Groups");

    public static GroupConfig Load(string target)
    {
        UITheme.Load();
        if (string.IsNullOrEmpty(target) || target.Equals("--demo", StringComparison.OrdinalIgnoreCase))
        {
            return LoadGamesHub();
        }

        if (target.EndsWith(".json", StringComparison.OrdinalIgnoreCase))
            return FromJsonFile(target);

        if (Directory.Exists(target))
            return FromFolder(target);

        if (File.Exists(target))
        {
            string ext = Path.GetExtension(target);
            if (ext.Equals(".lnk", StringComparison.OrdinalIgnoreCase))
            {
                string? resolved = ShortcutResolver.Resolve(target);
                if (!string.IsNullOrEmpty(resolved))
                {
                    if (Directory.Exists(resolved)) return FromFolder(resolved);
                    if (File.Exists(resolved)) return SingleFile(resolved);
                }
                return SingleFile(target);
            }
            return SingleFile(target);
        }

        throw new FileNotFoundException("Nothing found at \"" + target + "\"");
    }

    public static GroupConfig FromFolder(string folder)
    {
        string ini = Path.Combine(folder, "radial.json");
        if (File.Exists(ini)) return FromJsonFile(ini);

        var group = new GroupConfig();
        group.Name = LastSegment(folder);
        group.IconPath = folder;
        group.Source = folder;

        var files = new List<ItemConfig>();
        var folders = new List<ItemConfig>();
        var skip = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "radial.json", "desktop.ini", "autorun.inf", "thumbs.db"
        };

        foreach (var fi in new DirectoryInfo(folder).GetFiles())
        {
            if ((fi.Attributes & (FileAttributes.Hidden | FileAttributes.System)) != 0) continue;
            if (skip.Contains(fi.Name)) continue;
            string ext = fi.Extension.ToLowerInvariant();
            if (Array.IndexOf(LaunchableExtensions, ext) < 0) continue;

            var it = new ItemConfig();
            it.Label = CleanLabel(fi.Name, ext);
            it.Path = fi.FullName;
            it.WorkingDir = fi.DirectoryName;
            files.Add(it);
        }

        foreach (var di in new DirectoryInfo(folder).GetDirectories())
        {
            if ((di.Attributes & (FileAttributes.Hidden | FileAttributes.System)) != 0) continue;
            var it = new ItemConfig();
            it.Label = di.Name;
            it.Path = di.FullName;
            folders.Add(it);
        }

        SortNatural(files);
        SortNatural(folders);
        group.Items.AddRange(files);
        group.Items.AddRange(folders);

        if (group.Items.Count == 0)
        {
            return LoadGamesHub();
        }
        return group;
    }

    public static GroupConfig FromJsonFile(string jsonPath)
    {
        if (string.IsNullOrWhiteSpace(jsonPath) || !File.Exists(jsonPath))
            return LoadGamesHub();

        Dictionary<string, object>? root = null;
        try
        {
            var ser = new JavaScriptSerializer();
            object? des = ser.DeserializeObject(File.ReadAllText(jsonPath));
            root = des as Dictionary<string, object>;
        }
        catch { }

        if (root == null)
            return LoadGamesHub();

        string dir = Path.GetDirectoryName(Path.GetFullPath(jsonPath)) ?? "";
        var group = new GroupConfig();
        group.Source = jsonPath;
        group.Name = ValueStr(root, "group");
        if (string.IsNullOrEmpty(group.Name)) group.Name = ValueStr(root, "name");
        if (string.IsNullOrEmpty(group.Name)) group.Name = Path.GetFileNameWithoutExtension(jsonPath);

        string? accent = ValueStr(root, "accent");
        if (!string.IsNullOrEmpty(accent)) group.Accent = accent;

        string? theme = ValueStr(root, "theme");
        if (!string.IsNullOrEmpty(theme)) group.Theme = theme;

        string? center = ValueStr(root, "center");
        if (!string.IsNullOrEmpty(center)) group.Center = center.Trim().ToLowerInvariant();

        string? icon = ValueStr(root, "icon");
        if (!string.IsNullOrEmpty(icon)) group.IconPath = ResolvePath(dir, icon);

        if (root.TryGetValue("items", out var itemsObj))
        {
            var arr = AsEnumerable(itemsObj);
            if (arr != null)
            {
                foreach (object o in arr)
                {
                    if (o is not Dictionary<string, object> it) continue;

                    string? path = ValueStr(it, "path");
                    string? wheelRef = ValueStr(it, "wheel");
                    if (string.IsNullOrEmpty(path) && string.IsNullOrEmpty(wheelRef)) continue;
                    if (!string.IsNullOrEmpty(path)) path = ResolvePath(dir, path);

                    var item = new ItemConfig();
                    item.Path = path;
                    item.Label = ValueStr(it, "label");
                    if (string.IsNullOrEmpty(item.Label)) item.Label = ValueStr(it, "name");
                    if (string.IsNullOrEmpty(item.Label) && !string.IsNullOrEmpty(path))
                        item.Label = CleanLabel(Path.GetFileName(path) ?? "", Path.GetExtension(path) ?? "");
                    item.Args = ValueStr(it, "args");
                    string? wd = ValueStr(it, "workingDir");
                    item.WorkingDir = string.IsNullOrEmpty(wd) ? null : ResolvePath(dir, wd);
                    string? ic = ValueStr(it, "icon");
                    item.IconPath = string.IsNullOrEmpty(ic) ? null : ResolvePath(dir, ic);
                    item.Wheel = ValueStr(it, "wheel");
                    item.Date = ValueStr(it, "date");
                    item.Universe = ValueStr(it, "universe");
                    item.Desc = ValueStr(it, "desc");

                    if (it.TryGetValue("franchise", out var frObj))
                    {
                        var frArr = AsEnumerable(frObj);
                        if (frArr != null)
                        {
                            var fr = new List<ItemConfig>();
                            foreach (object fo in frArr)
                            {
                                if (fo is not Dictionary<string, object> fd) continue;
                                string? fp = ValueStr(fd, "path");
                                if (string.IsNullOrEmpty(fp)) continue;
                                var ci = new ItemConfig();
                                ci.Path = ResolvePath(dir, fp);
                                ci.Label = ValueStr(fd, "label");
                                if (string.IsNullOrEmpty(ci.Label)) ci.Label = ValueStr(fd, "name");
                                if (string.IsNullOrEmpty(ci.Label) && !string.IsNullOrEmpty(ci.Path))
                                    ci.Label = CleanLabel(Path.GetFileName(ci.Path) ?? "", Path.GetExtension(ci.Path) ?? "");
                                string? ciIcon = ValueStr(fd, "icon");
                                ci.IconPath = string.IsNullOrEmpty(ciIcon) ? null : ResolvePath(dir, ciIcon);
                                ci.Date = ValueStr(fd, "date");
                                fr.Add(ci);
                            }
                            if (fr.Count > 0) item.Franchise = fr;
                        }
                    }

                    group.Items.Add(item);
                }
            }
        }

        if (group.Items.Count == 0) return LoadGamesHub();
        return group;
    }

    public static GroupConfig SingleFile(string file)
    {
        var group = new GroupConfig();
        group.Name = Path.GetFileNameWithoutExtension(file);
        group.IconPath = file;
        group.Source = file;

        var open = new ItemConfig();
        open.Label = "Open";
        open.Path = file;
        group.Items.Add(open);

        var reveal = new ItemConfig();
        reveal.Label = "Show in Folder";
        reveal.Path = "C:\\Windows\\explorer.exe";
        reveal.Args = "/select,\"" + file + "\"";
        group.Items.Add(reveal);
        return group;
    }

    public static GroupConfig LoadGamesHub()
    {
        UITheme.Load();
        var group = new GroupConfig();
        group.Name = "Games";
        group.Accent = "#A855F7";
        group.Theme = "neon";
        group.Source = null;
        group.Center = "gamble";

        var detected = Discovery.GameDiscoveryService.GetLibrary();
        foreach (var g in detected)
        {
            var it = new ItemConfig();
            it.Label = g.Name;
            it.Path = g.LaunchTarget;
            it.Args = g.LaunchArgs;
            it.WorkingDir = g.InstallDir;
            it.IconPath = !string.IsNullOrEmpty(g.ExePath) ? g.ExePath : (!string.IsNullOrEmpty(g.InstallDir) ? g.InstallDir : g.LaunchTarget);
            it.SteamAppId = g.SteamAppId;
            it.Source = g.Source;
            it.UniqueId = g.UniqueId;
            it.ExePath = g.ExePath;
            it.MediaLookupName = g.GetMediaLookupName();
            group.Items.Add(it);
        }

        return group;
    }

    public static GroupConfig? LoadSubWheel(string name, GroupConfig from)
    {
        if (string.IsNullOrEmpty(name)) return null;
        var c = new List<string>();
        try
        {
            string baseDir = string.IsNullOrEmpty(from.Source) || !File.Exists(from.Source)
                ? GroupsRoot
                : Path.GetDirectoryName(Path.GetFullPath(from.Source)) ?? GroupsRoot;
            c.Add(Path.Combine(baseDir, name, "radial.json"));
        }
        catch { }
        c.Add(Path.Combine(GroupsRoot, name, "radial.json"));

        foreach (string cand in c)
        {
            try
            {
                if (File.Exists(cand)) return FromJsonFile(cand);
            }
            catch { }
        }
        return null;
    }

    public static GroupConfig? LoadHubWheel()
    {
        try
        {
            string f = Path.Combine(GroupsRoot, "Games", "radial.json");
            if (File.Exists(f)) return FromJsonFile(f);
        }
        catch { }
        return null;
    }

    public static readonly HashSet<string> ExcludedNonGameApps = new(StringComparer.OrdinalIgnoreCase)
    {
        "Antigravity", "Antigravity IDE", "Visual Studio", "Visual Studio Code",
        "Visual Studio 2022", "Cursor", "Flowgorithm", "NetMod",
        "Google Chrome", "Microsoft Edge", "Personal - Edge",
        "Telegram", "Discord", "Internet Download Manager", "OBS Studio",
        "OpenCode", "Firefox", "Opera", "Brave", "Spotify",
        "VLC media player", "7-Zip", "WinRAR", "Notepad++", "Paint",
        "Calculator", "Snipping Tool", "PowerShell", "Terminal", "Command Prompt",
        "Steam", "Epic Games Launcher", "Riot Client", "Battle.net",
        "EA", "Ubisoft Connect", "GOG GALAXY", "Language Selector", "language.changer",
        "ValShop", "Settings", "Open", "Show in Folder", "Back", "Games"
    };

    public static bool IsExcludedGame(string? label, string? path)
    {
        if (string.IsNullOrWhiteSpace(label)) return true;
        string clean = label.Trim();
        if (ExcludedNonGameApps.Contains(clean)) return true;
        if (clean.EndsWith(" Studio", StringComparison.OrdinalIgnoreCase)) return true;

        if (!string.IsNullOrEmpty(path))
        {
            if (ProcessLauncher.IsHelperExecutable(path)) return true;
            try
            {
                string fileName = Path.GetFileNameWithoutExtension(path);
                if (ExcludedNonGameApps.Contains(fileName)) return true;
            }
            catch { }
        }
        return false;
    }

    public static List<ItemConfig> AllGames()
    {
        var pool = new List<ItemConfig>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        try
        {
            var detected = Discovery.GameDiscoveryService.GetLibrary();
            if (detected != null && detected.Count > 0)
            {
                foreach (var g in detected)
                {
                    if (g == null || string.IsNullOrWhiteSpace(g.Name)) continue;
                    if (IsExcludedGame(g.Name, g.LaunchTarget)) continue;

                    var it = new ItemConfig();
                    it.Label = g.Name;
                    it.Path = g.LaunchTarget;
                    it.Args = g.LaunchArgs;
                    it.WorkingDir = g.InstallDir;
                    it.IconPath = !string.IsNullOrEmpty(g.ExePath) ? g.ExePath : (!string.IsNullOrEmpty(g.InstallDir) ? g.InstallDir : g.LaunchTarget);
                    it.SteamAppId = g.SteamAppId;
                    it.Source = g.Source;
                    it.UniqueId = g.UniqueId;
                    it.ExePath = g.ExePath;
                    AddToPool(pool, seen, it);
                }
            }
        }
        catch { }

        if (pool.Count == 0)
        {
            try
            {
                string root = GroupsRoot;
                if (Directory.Exists(root))
                {
                    foreach (string dir in Directory.GetDirectories(root))
                    {
                        string group = Path.GetFileName(dir);
                        if (group.Equals("Games", StringComparison.OrdinalIgnoreCase)) continue;
                        string json = Path.Combine(dir, "radial.json");
                        if (!File.Exists(json)) continue;
                        GroupConfig g;
                        try { g = FromJsonFile(json); } catch { continue; }
                        foreach (var it in g.Items)
                        {
                            AddToPool(pool, seen, it);
                            if (it.Franchise != null)
                            {
                                foreach (var ci in it.Franchise) AddToPool(pool, seen, ci);
                            }
                        }
                    }
                }
            }
            catch { }
        }

        return pool;
    }

    private static void AddToPool(List<ItemConfig> pool, HashSet<string> seen, ItemConfig it)
    {
        if (it == null || string.IsNullOrEmpty(it.Path)) return;
        if (IsExcludedGame(it.Label, it.Path)) return;

        string key = !string.IsNullOrEmpty(it.UniqueId) ? it.UniqueId : it.Path;
        if (!seen.Add(key)) return;

        string p = it.Path;
        if (p.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase) ||
            p.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ||
            p.EndsWith(".url", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("steam:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("com.epicgames.launcher:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("uplay:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("battlenet:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("origin:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("goggalaxy:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("http:", StringComparison.OrdinalIgnoreCase) ||
            p.StartsWith("https:", StringComparison.OrdinalIgnoreCase))
        {
            pool.Add(it);
        }
    }

    public static IEnumerable<object>? AsEnumerable(object? obj)
    {
        if (obj is IEnumerable<object> seq) return seq;
        if (obj is System.Collections.IEnumerable nonGen)
            return nonGen.Cast<object>();
        return null;
    }

    public static string? ValueStr(Dictionary<string, object> d, string key)
    {
        if (d.TryGetValue(key, out var v) && v != null) return v.ToString();
        return null;
    }

    public static string? ResolvePath(string baseDir, string? path)
    {
        if (string.IsNullOrEmpty(path)) return null;
        try
        {
            if (Path.IsPathRooted(path)) return Path.GetFullPath(path);
            return Path.Combine(baseDir, path);
        }
        catch { return path; }
    }

    public static string CleanLabel(string fileName, string ext)
    {
        string label = fileName;
        if (!string.IsNullOrEmpty(ext) &&
            (ext.Equals(".lnk", StringComparison.OrdinalIgnoreCase) ||
             ext.Equals(".exe", StringComparison.OrdinalIgnoreCase) ||
             ext.Equals(".url", StringComparison.OrdinalIgnoreCase) ||
             ext.Equals(".bat", StringComparison.OrdinalIgnoreCase) ||
             ext.Equals(".cmd", StringComparison.OrdinalIgnoreCase) ||
             ext.Equals(".msc", StringComparison.OrdinalIgnoreCase)))
        {
            label = Path.GetFileNameWithoutExtension(fileName);
        }
        return string.IsNullOrEmpty(label) ? fileName : label;
    }

    public static string LastSegment(string path)
    {
        try { return Path.GetFileName(Path.GetFullPath(path.TrimEnd('\\'))); }
        catch { return "Group"; }
    }

    public static void SortNatural(List<ItemConfig> items)
    {
        items.Sort((a, b) => Native.StrCmpLogicalW(a.Label, b.Label));
    }

    private static Dictionary<string, string>? _artCache;

    public static string? ArtFor(string label)
    {
        if (string.IsNullOrEmpty(label)) return null;
        _artCache ??= new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        if (_artCache.TryGetValue(label, out var v)) return v;
        string safe = CleanFileForArt(label);
        string f = Path.Combine(GroupsRoot, "Art", safe + ".jpg");
        v = File.Exists(f) ? f : null;
        _artCache[label] = v!;
        return v;
    }

    public static string CleanFileForArt(string s)
    {
        char[] bad = { '\\', '/', ':', '*', '?', '"', '<', '>', '|' };
        foreach (char c in bad) s = s.Replace(c, ' ');
        string[] parts = s.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
        return string.Join(" ", parts);
    }

    public static string? FindWheelFor(string label)
    {
        if (string.IsNullOrEmpty(label)) return null;
        string lo = label.Trim().ToLowerInvariant();
        string? best = null;
        int bestCount = int.MaxValue;
        try
        {
            string root = GroupsRoot;
            if (Directory.Exists(root))
            {
                foreach (string dir in Directory.GetDirectories(root))
                {
                    string name = Path.GetFileName(dir);
                    if (name.Equals("Games", StringComparison.OrdinalIgnoreCase)) continue;
                    string json = Path.Combine(dir, "radial.json");
                    if (!File.Exists(json)) continue;
                    GroupConfig g;
                    try { g = FromJsonFile(json); } catch { continue; }
                    if (g.Items.Count == 0) continue;
                    bool hit = false;
                    foreach (ItemConfig it in g.Items)
                    {
                        if (it.Label != null && it.Label.ToLowerInvariant().Equals(lo)) { hit = true; break; }
                        if (it.Franchise != null)
                        {
                            foreach (ItemConfig ci in it.Franchise)
                                if (ci.Label != null && ci.Label.ToLowerInvariant().Equals(lo)) { hit = true; break; }
                        }
                        if (hit) break;
                    }
                    if (hit && g.Items.Count < bestCount) { best = name; bestCount = g.Items.Count; }
                }
            }
        }
        catch { }
        return best;
    }
}
