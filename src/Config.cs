using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Windows.Media;   // Color (accent parsing)

namespace RadialLauncher
{
    public class ItemConfig
    {
        public string Label;
        public string Path;
        public string IconPath;
        public string Args;
        public string WorkingDir;
        public string Wheel;                    // open this sub-wheel instead of launching
        public string Date;                     // release date (yyyy-MM-dd when known)
        public string Desc;                     // short description
        public string Universe;                 // multiverse tag on franchise primaries
        public List<ItemConfig> Franchise;      // rest of the game series (pop-out slices)
        public string SteamAppId;
        public string Source;
        public string UniqueId;
        internal string MediaLookupName;
    }

    public class GroupConfig
    {
        public string Name;
        public string IconPath;
        public string Accent = "#FF7A2E";
        public string Theme;
        public string Source;
        public string Center;                   // "gamble" | "back" | null (close)
        public List<ItemConfig> Items = new List<ItemConfig>();
    }

    public static class Config
    {
        static readonly string[] LaunchableExtensions =
            { ".lnk", ".exe", ".url", ".bat", ".cmd", ".msc" };

        // ------------------------------------------------------------------
        // Entry point: figure out what the user right-clicked / passed
        // ------------------------------------------------------------------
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
                string ext = System.IO.Path.GetExtension(target);
                if (ext.Equals(".lnk", StringComparison.OrdinalIgnoreCase))
                {
                    string resolved = ShortcutTarget(target);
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

        // ------------------------------------------------------------------
        // Folder -> wheel of everything launchable inside it
        // ------------------------------------------------------------------
        static GroupConfig FromFolder(string folder)
        {
            string ini = Path.Combine(folder, "radial.json");
            if (File.Exists(ini)) return FromJsonFile(ini);

            GroupConfig group = new GroupConfig();
            group.Name = LastSegment(folder);
            group.IconPath = folder;
            group.Source = folder;

            List<ItemConfig> files = new List<ItemConfig>();
            List<ItemConfig> folders = new List<ItemConfig>();
            var skip = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            skip.Add("radial.json");
            skip.Add("desktop.ini");
            skip.Add("autorun.inf");
            skip.Add("thumbs.db");

            foreach (FileInfo fi in new DirectoryInfo(folder).GetFiles())
            {
                if ((fi.Attributes & (FileAttributes.Hidden | FileAttributes.System)) != 0) continue;
                if (skip.Contains(fi.Name)) continue;
                string ext = fi.Extension.ToLowerInvariant();
                if (Array.IndexOf(LaunchableExtensions, ext) < 0) continue;
                ItemConfig it = new ItemConfig();
                it.Label = CleanLabel(fi.Name, ext);
                it.Path = fi.FullName;
                it.WorkingDir = fi.DirectoryName;
                files.Add(it);
            }

            foreach (DirectoryInfo di in new DirectoryInfo(folder).GetDirectories())
            {
                if ((di.Attributes & (FileAttributes.Hidden | FileAttributes.System)) != 0) continue;
                ItemConfig it = new ItemConfig();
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
                // Nothing launchable in this folder: open Games Hub instead of dummy item
                return LoadGamesHub();
            }
            return group;
        }

        // ------------------------------------------------------------------
        // Config file: radial.json  (or any *.json group file)
        // ------------------------------------------------------------------
        public static IEnumerable<object> AsEnumerable(object obj)
        {
            if (obj is IEnumerable<object> seq) return seq;
            if (obj is System.Collections.IEnumerable nonGen)
                return nonGen.Cast<object>();
            return null;
        }

        public static GroupConfig FromJsonFile(string jsonPath)
        {
            if (string.IsNullOrWhiteSpace(jsonPath) || !File.Exists(jsonPath))
                return LoadGamesHub();

            Dictionary<string, object> root = null;
            try
            {
                JavaScriptSerializer ser = new JavaScriptSerializer();
                object des = ser.DeserializeObject(File.ReadAllText(jsonPath));
                root = des as Dictionary<string, object>;
            }
            catch { }

            if (root == null)
            {
                // Graceful fallback on bad or invalid JSON
                return LoadGamesHub();
            }

            string dir = Path.GetDirectoryName(System.IO.Path.GetFullPath(jsonPath)) ?? "";
            GroupConfig group = new GroupConfig();
            group.Source = jsonPath;
            group.Name = ValueStr(root, "group");
            if (string.IsNullOrEmpty(group.Name))
                group.Name = ValueStr(root, "name");
            if (string.IsNullOrEmpty(group.Name))
                group.Name = System.IO.Path.GetFileNameWithoutExtension(jsonPath);

            string accent = ValueStr(root, "accent");
            if (!string.IsNullOrEmpty(accent)) group.Accent = accent;

            string theme = ValueStr(root, "theme");
            if (!string.IsNullOrEmpty(theme)) group.Theme = theme;

            string center = ValueStr(root, "center");
            if (!string.IsNullOrEmpty(center))
            {
                string c = center.Trim().ToLowerInvariant();
                group.Center = c;
            }

            string icon = ValueStr(root, "icon");
            if (!string.IsNullOrEmpty(icon)) group.IconPath = ResolvePath(dir, icon);

            object itemsObj;
            if (root.TryGetValue("items", out itemsObj))
            {
                var arr = AsEnumerable(itemsObj);
                if (arr != null)
                {
                    foreach (object o in arr)
                    {
                        Dictionary<string, object> it = o as Dictionary<string, object>;
                        if (it == null) continue;

                        string path = ValueStr(it, "path");
                        string wheelRef = ValueStr(it, "wheel");
                        if (string.IsNullOrEmpty(path) && string.IsNullOrEmpty(wheelRef)) continue;
                        if (!string.IsNullOrEmpty(path))
                            path = ResolvePath(dir, path);

                        ItemConfig item = new ItemConfig();
                        item.Path = path;
                        item.Label = ValueStr(it, "label");
                        if (string.IsNullOrEmpty(item.Label))
                            item.Label = ValueStr(it, "name");
                        if (string.IsNullOrEmpty(item.Label) && !string.IsNullOrEmpty(path))
                            item.Label = CleanLabel(System.IO.Path.GetFileName(path), System.IO.Path.GetExtension(path));
                        item.Args = ValueStr(it, "args");
                        string wd = ValueStr(it, "workingDir");
                        item.WorkingDir = string.IsNullOrEmpty(wd) ? null : ResolvePath(dir, wd);
                        string ic = ValueStr(it, "icon");
                        item.IconPath = string.IsNullOrEmpty(ic) ? null : ResolvePath(dir, ic);
                        item.Wheel = ValueStr(it, "wheel");
                        item.Date = ValueStr(it, "date");
                        item.Universe = ValueStr(it, "universe");
                        item.Desc = ValueStr(it, "desc");

                        // franchise: rest of the series as sub-slices
                        object frObj;
                        if (it.TryGetValue("franchise", out frObj))
                        {
                            var frArr = AsEnumerable(frObj);
                            if (frArr != null)
                            {
                                List<ItemConfig> fr = new List<ItemConfig>();
                                foreach (object fo in frArr)
                                {
                                    Dictionary<string, object> fd = fo as Dictionary<string, object>;
                                    if (fd == null) continue;
                                    string fp = ValueStr(fd, "path");
                                    if (string.IsNullOrEmpty(fp)) continue;
                                    ItemConfig ci = new ItemConfig();
                                    ci.Path = ResolvePath(dir, fp);
                                    ci.Label = ValueStr(fd, "label");
                                    if (string.IsNullOrEmpty(ci.Label))
                                        ci.Label = ValueStr(fd, "name");
                                    if (string.IsNullOrEmpty(ci.Label))
                                        ci.Label = CleanLabel(System.IO.Path.GetFileName(ci.Path),
                                            System.IO.Path.GetExtension(ci.Path));
                                    string ciIcon = ValueStr(fd, "icon");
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

            if (group.Items.Count == 0)
            {
                return LoadGamesHub();
            }
            return group;
        }

        // ------------------------------------------------------------------
        // A single file icon was clicked: wheel with useful actions
        // ------------------------------------------------------------------
        static GroupConfig SingleFile(string file)
        {
            GroupConfig group = new GroupConfig();
            group.Name = System.IO.Path.GetFileNameWithoutExtension(file);
            group.IconPath = file;
            group.Source = file;

            ItemConfig open = new ItemConfig();
            open.Label = "Open";
            open.Path = file;
            group.Items.Add(open);

            ItemConfig reveal = new ItemConfig();
            reveal.Label = "Show in Folder";
            reveal.Path = "C:\\Windows\\explorer.exe";
            reveal.Args = "/select,\"" + file + "\"";
            group.Items.Add(reveal);
            return group;
        }

        // ------------------------------------------------------------------
        // Games Hub (automatically populated by GameDiscoveryService)
        // ------------------------------------------------------------------
        public static GroupConfig LoadGamesHub()
        {
            UITheme.Load();
            GroupConfig group = new GroupConfig();
            group.Name = "Games";
            group.Accent = "#A855F7";
            group.Theme = "neon";
            group.Source = null;
            group.Center = "gamble";

            var detected = Discovery.GameDiscoveryService.GetLibrary();
            foreach (var g in detected)
            {
                ItemConfig it = new ItemConfig();
                it.Label = g.Name;
                it.Path = g.LaunchTarget;
                it.Args = g.LaunchArgs;
                it.WorkingDir = g.InstallDir;
                it.IconPath = !string.IsNullOrEmpty(g.ExePath) ? g.ExePath : (!string.IsNullOrEmpty(g.InstallDir) ? g.InstallDir : g.LaunchTarget);
                it.SteamAppId = g.SteamAppId;
                it.Source = g.Source;
                it.UniqueId = g.UniqueId;
                it.MediaLookupName = g.GetMediaLookupName();
                group.Items.Add(it);
            }

            return group;
        }

        static void Add(GroupConfig group, string label, string path)
        {
            ItemConfig it = new ItemConfig();
            it.Label = label;
            it.Path = path;
            group.Items.Add(it);
        }

        // ------------------------------------------------------------------
        // Sub-wheel navigation + gamble helpers
        // ------------------------------------------------------------------
        public static string GroupsRoot
        {
            get
            {
                return Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
                    "Game Groups");
            }
        }

        /// <summary>Load a named wheel referenced by the hub ("wheel": "Action & Combat").
        /// Looks next to the hub's config first, then in Game Groups.</summary>
        public static GroupConfig LoadSubWheel(string name, GroupConfig from)
        {
            if (string.IsNullOrEmpty(name)) return null;
            string[] candidates;
            List<string> c = new List<string>();
            try
            {
                string baseDir = string.IsNullOrEmpty(from.Source) || !File.Exists(from.Source)
                    ? GroupsRoot
                    : Path.GetDirectoryName(Path.GetFullPath(from.Source)) ?? GroupsRoot;
                c.Add(Path.Combine(baseDir, name, "radial.json"));
            }
            catch { }
            c.Add(Path.Combine(GroupsRoot, name, "radial.json"));
            candidates = c.ToArray();
            foreach (string cand in candidates)
            {
                try
                {
                    if (File.Exists(cand)) return FromJsonFile(cand);
                }
                catch { }
            }
            return null;
        }

        public static readonly HashSet<string> ExcludedNonGameApps = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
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

        public static bool IsExcludedGame(string label, string path)
        {
            if (string.IsNullOrWhiteSpace(label)) return true;

            string clean = label.Trim();
            if (ExcludedNonGameApps.Contains(clean)) return true;
            if (clean.EndsWith(" Studio", StringComparison.OrdinalIgnoreCase)) return true;

            if (!string.IsNullOrEmpty(path))
            {
                if (IsHelperExecutable(path)) return true;
                try
                {
                    string fileName = Path.GetFileNameWithoutExtension(path);
                    if (ExcludedNonGameApps.Contains(fileName)) return true;
                }
                catch { }
            }

            return false;
        }

        /// <summary>Every game in every generated wheel and discovered library (flattened, de-duplicated).
        /// Used by the GAMBLE dice in the centre of the hub wheel.</summary>
        public static List<ItemConfig> AllGames()
        {
            List<ItemConfig> pool = new List<ItemConfig>();
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            try
            {
                // Discovered games from GameDiscoveryService are the primary verified source of games
                var detected = Discovery.GameDiscoveryService.GetLibrary();
                if (detected != null && detected.Count > 0)
                {
                    foreach (var g in detected)
                    {
                        if (g == null || string.IsNullOrWhiteSpace(g.Name)) continue;
                        if (IsExcludedGame(g.Name, g.LaunchTarget)) continue;

                        ItemConfig it = new ItemConfig();
                        it.Label = g.Name;
                        it.Path = g.LaunchTarget;
                        it.Args = g.LaunchArgs;
                        it.WorkingDir = g.InstallDir;
                        it.IconPath = !string.IsNullOrEmpty(g.ExePath) ? g.ExePath : (!string.IsNullOrEmpty(g.InstallDir) ? g.InstallDir : g.LaunchTarget);
                        it.SteamAppId = g.SteamAppId;
                        it.Source = g.Source;
                        it.UniqueId = g.UniqueId;
                        AddToPool(pool, seen, it);
                    }
                }
            }
            catch { }

            // If discovery found no games, fallback to checking custom wheels in Game Groups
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
                            if (group.Equals("Games", StringComparison.OrdinalIgnoreCase)) continue; // hub itself
                            string json = Path.Combine(dir, "radial.json");
                            if (!File.Exists(json)) continue;
                            GroupConfig g;
                            try { g = FromJsonFile(json); } catch { continue; }
                            foreach (ItemConfig it in g.Items)
                            {
                                AddToPool(pool, seen, it);
                                if (it.Franchise != null)
                                    foreach (ItemConfig ci in it.Franchise) AddToPool(pool, seen, ci);
                            }
                        }
                    }
                }
                catch { }
            }

            return pool;
        }

        static void AddToPool(List<ItemConfig> pool, HashSet<string> seen, ItemConfig it)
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

        // ==================================================================
        // UI theme  (Documents\Game Groups\theme.json, written by Theme Studio)
        // ==================================================================
        public class UITheme
        {
            public static UITheme Cur = new UITheme();

            public static void Load()
            {
                try
                {
                    string file = Path.Combine(GroupsRoot, "theme.json");
                    if (!File.Exists(file)) return;
                    JavaScriptSerializer ser = new JavaScriptSerializer();
                    object o = ser.DeserializeObject(File.ReadAllText(file));
                    Dictionary<string, object> d = o as Dictionary<string, object>;
                    if (d == null) return;
                    UITheme t = new UITheme();
                    Num(d, "centerRadius", ref t.CenterRadius);
                    Num(d, "innerGap", ref t.InnerGap);
                    Num(d, "slicePad", ref t.SlicePad);
                    Num(d, "tileSize", ref t.TileSize);
                    Num(d, "animSpeed", ref t.AnimSpeed);
                    Num(d, "openEase", ref t.OpenEase);
                    if (t.OpenEase < 1.5) t.OpenEase = 1.5;
                    Num(d, "fontScale", ref t.FontScale);
                    Num(d, "dimAlpha", ref t.DimAlpha);
                    t.FontFamily = Str(d, "fontFamily") ?? t.FontFamily;
                    t.Accent = Str(d, "accent") ?? t.Accent;
                    object b; if (d.TryGetValue("adaptive", out b)) t.Adaptive = ValueBool(b); 
                    if (d.TryGetValue("sounds", out b)) t.Sounds = ValueBool(b);
                    t.OpenSound = Str(d, "openSound");
                    t.DiceSound = Str(d, "diceSound");
                    Cur = t;
                }
                catch { }
            }

            static void Num(Dictionary<string, object> d, string k, ref double f)
            {
                object v; if (d.TryGetValue(k, out v) && v != null) { try { f = Convert.ToDouble(v); } catch { } }
            }
            static string Str(Dictionary<string, object> d, string k)
            {
                object v; if (d.TryGetValue(k, out v) && v != null) return v.ToString();
                return null;
            }
            static bool ValueBool(object o)
            {
                if (o is bool) return (bool)o;
                return o != null && o.ToString().Equals("true", StringComparison.OrdinalIgnoreCase);
            }

            // defaults (all customisable by Theme Studio)
            public double CenterRadius = 82;
            public double InnerGap = 10;
            public double SlicePad = 1.6;
            public double TileSize = 50;
            public double AnimSpeed = 1;
            public double OpenEase = 3;
            public double FontScale = 1;
            public double DimAlpha = 0.48;
            public string FontFamily = "Segoe UI";
            public string Accent;               // "auto" colour override, null = per-group accent
            public bool Adaptive = true;        // recolour by hovered game's artwork
            public bool Sounds = true;
            public string OpenSound;            // path to .wav (relative to Game Groups or absolute)
            public string DiceSound;
        }

        // ==================================================================
        // Steam playtime, artwork and the personal launch log
        // ==================================================================
        static Dictionary<string, double> _playtime;
        public static Dictionary<string, double> Playtime
        {
            get
            {
                if (_playtime == null)
                {
                    _playtime = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
                    try
                    {
                        string f = Path.Combine(GroupsRoot, "_playtime.json");
                        if (File.Exists(f))
                        {
                            object o = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(f));
                            Dictionary<string, object> d = o as Dictionary<string, object>;
                            if (d != null)
                                foreach (var p in d)
                                    try { _playtime[p.Key] = Convert.ToDouble(p.Value); } catch { }
                        }
                    }
                    catch { }
                }
                return _playtime;
            }
        }

        /// <summary>Known playtime in minutes for a label (exact, then fuzzy).</summary>
        public static double MinutesFor(string label)
        {
            if (string.IsNullOrEmpty(label) || Playtime.Count == 0) return 0;
            string k = label.Trim().ToLowerInvariant();
            double m;
            if (Playtime.TryGetValue(k, out m)) return m;
            foreach (var p in Playtime)
            {
                if (p.Key.Contains(k) || k.Contains(p.Key)) return p.Value;
            }
            // punctuation/space-insensitive: "a way out" <-> "AWayOut"
            string nk = NormalizeKey(label);
            if (nk.Length == 0) return 0;
            if (NormPlaytime().TryGetValue(nk, out m)) return m;
            foreach (var p in NormPlaytime())
            {
                if (p.Key.Contains(nk) || nk.Contains(p.Key)) return p.Value;
            }
            return 0;
        }

        static Dictionary<string, double> _normPlaytime;
        static Dictionary<string, double> NormPlaytime()
        {
            if (_normPlaytime == null)
            {
                _normPlaytime = new Dictionary<string, double>();
                foreach (var p in Playtime)
                    _normPlaytime[NormalizeKey(p.Key)] = p.Value;
            }
            return _normPlaytime;
        }

        /// <summary>Lowercase alphanumeric only ("Don't Sta.. Together" -> "dontstarvetogether").</summary>
        public static string NormalizeKey(string s)
        {
            if (string.IsNullOrEmpty(s)) return "";
            System.Text.StringBuilder sb = new System.Text.StringBuilder(s.Length);
            foreach (char c in s.ToLowerInvariant())
                if (char.IsLetterOrDigit(c)) sb.Append(c);
            return sb.ToString();
        }

        static Dictionary<string, string> _artCache;
        /// <summary>Local cover art downloaded by the generator (Art\<clean label>.jpg).</summary>
        public static string ArtFor(string label)
        {
            if (string.IsNullOrEmpty(label)) return null;
            if (_artCache == null) _artCache = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            string v;
            if (_artCache.TryGetValue(label, out v)) return v;
            string safe = CleanFileForArt(label);
            string f = Path.Combine(GroupsRoot, "Art", safe + ".jpg");
            v = File.Exists(f) ? f : null;
            _artCache[label] = v;
            return v;
        }

        static string CleanFileForArt(string s)
        {
            char[] bad = { '\\', '/', ':', '*', '?', '"', '<', '>', '|' };
            foreach (char c in bad) s = s.Replace(c, ' ');
            string[] parts = s.Split(new char[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            return string.Join(" ", parts);
        }

        /// <summary>Average colour of a local artwork, saturated enough to use as accent.</summary>
        public static System.Windows.Media.Color AverageColor(string imageFile)
        {
            try
            {
                using (System.Drawing.Bitmap bmp = new System.Drawing.Bitmap(imageFile))
                {
                    double r = 0, g = 0, b = 0; int n = 0;
                    int w = bmp.Width, h = bmp.Height;
                    for (int y = 2; y < h - 2; y += 6)
                    {
                        for (int x = 2; x < w - 2; x += 6)
                        {
                            System.Drawing.Color c = bmp.GetPixel(x, y);
                            r += c.R; g += c.G; b += c.B; n++;
                        }
                    }
                    if (n == 0) return Colors.Transparent;
                    Color baseC = Color.FromRgb(
                        (byte)Math.Min(255, r / n), (byte)Math.Min(255, g / n), (byte)Math.Min(255, b / n));
                    return EnrichAccent(baseC);
                }
            }
            catch { return Colors.Transparent; }
        }

        public static Color EnrichAccent(Color c)
        {
            // HSV lift so the sampled colour always reads as a usable accent
            double r = c.R / 255.0, g = c.G / 255.0, b = c.B / 255.0;
            double max = Math.Max(r, Math.Max(g, b));
            double min = Math.Min(r, Math.Min(g, b));
            if (max <= 0) return c;
            double d = max - min;
            double h, s, v;
            v = max;
            s = max > 0 ? d / max : 0;
            if (d <= 0) h = 0;
            else if (max == r) h = 60 * (((g - b) / d) % 6);
            else if (max == g) h = 60 * ((b - r) / d + 2);
            else h = 60 * ((r - g) / d + 4);
            if (h < 0) h += 360;
            if (s < 0.20) { s = 0.52; }
            if (v < 0.45) { v = 0.55; }
            else if (v > 0.92) { v = 0.85; }
            double C = v * s;
            double hh = h / 60.0;
            double xx = C * (1 - Math.Abs(hh % 2 - 1));
            double rr = 0, gg = 0, bb = 0;
            if (hh < 1) { rr = C; gg = xx; }
            else if (hh < 2) { rr = xx; gg = C; }
            else if (hh < 3) { gg = C; bb = xx; }
            else if (hh < 4) { gg = xx; bb = C; }
            else if (hh < 5) { rr = xx; bb = C; }
            else { rr = C; bb = xx; }
            double mmm = v - C;
            return Color.FromRgb(
                (byte)((rr + mmm) * 255), (byte)((gg + mmm) * 255), (byte)((bb + mmm) * 255));
        }

        static readonly string LaunchLogPath = Path.Combine(GroupsRoot, "_launches.json");

        /// <summary>Record a launch (month + count) for Gaming Wrapped.</summary>
        public static void LogLaunch(string label)
        {
            if (string.IsNullOrEmpty(label)) return;
            try
            {
                Dictionary<string, object> log = new Dictionary<string, object>();
                if (File.Exists(LaunchLogPath))
                {
                    try
                    {
                        object o = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(LaunchLogPath));
                        Dictionary<string, object> d = o as Dictionary<string, object>;
                        if (d != null) log = d;
                    }
                    catch { }
                }
                object counts = log.ContainsKey("counts") ? log["counts"] : null;
                Dictionary<string, object> countsD = counts as Dictionary<string, object>;
                if (countsD == null) countsD = new Dictionary<string, object>();
                string k = label.ToLowerInvariant();
                double cnt = 0;
                if (countsD.ContainsKey(k)) { try { cnt = Convert.ToDouble(countsD[k]); } catch { } }
                countsD[k] = cnt + 1;
                log["counts"] = countsD;

                object monthsObj = log.ContainsKey("months") ? log["months"] : null;
                Dictionary<string, object> months = monthsObj as Dictionary<string, object>;
                if (months == null) months = new Dictionary<string, object>();
                string monthKey = DateTime.Now.ToString("yyyy-MM");
                double mc = 0;
                if (months.ContainsKey(monthKey)) { try { mc = Convert.ToDouble(months[monthKey]); } catch { } }
                months[monthKey] = mc + 1;
                log["months"] = months;

                File.WriteAllText(LaunchLogPath, new JavaScriptSerializer().Serialize(log));
            }
            catch { }
        }

        /// <summary>Find the smallest wheel that contains a game (voice commands).</summary>
        public static string FindWheelFor(string label)
        {
            if (string.IsNullOrEmpty(label)) return null;
            string lo = label.Trim().ToLowerInvariant();
            string best = null; int bestCount = int.MaxValue;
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
                            if (it.Label.ToLowerInvariant().Equals(lo)) { hit = true; break; }
                            if (it.Franchise != null)
                            {
                                foreach (ItemConfig ci in it.Franchise)
                                    if (ci.Label.ToLowerInvariant().Equals(lo)) { hit = true; break; }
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

        // ------------------------------------------------------------------
        // Sounds + Gaming Wrapped data
        // ------------------------------------------------------------------
        static readonly List<System.Windows.Media.MediaPlayer> _sounds =
            new List<System.Windows.Media.MediaPlayer>();

        public static void PlaySound(string file)
        {
            if (!UITheme.Cur.Sounds || string.IsNullOrEmpty(file)) return;
            try
            {
                string p = file;
                if (!Path.IsPathRooted(p)) p = Path.Combine(GroupsRoot, p);
                if (!File.Exists(p)) return;
                System.Windows.Media.MediaPlayer m = new System.Windows.Media.MediaPlayer();
                m.Open(new Uri(p));
                m.Volume = 0.6;
                m.Play();
                _sounds.Add(m);
                if (_sounds.Count > 8) _sounds.RemoveRange(0, _sounds.Count - 8);
            }
            catch { }
        }

        /// <summary>Top games by Steam playtime for the Gaming Wrapped wheel.</summary>
        public static List<KeyValuePair<string, double>> TopPlaytime(int count)
        {
            List<KeyValuePair<string, double>> list = new List<KeyValuePair<string, double>>();
            foreach (var p in Playtime)
            {
                if (p.Value > 0) list.Add(new KeyValuePair<string, double>(p.Key, p.Value));
            }
            list.Sort((a, b) => b.Value.CompareTo(a.Value));
            if (list.Count > count) list = list.GetRange(0, count);
            return list;
        }

        /// <summary>Minutes formatted as hours, e.g. "12.4 h".</summary>
        public static string HoursText(double minutes)
        {
            double h = minutes / 60.0;
            if (h >= 10) return h.ToString("0") + " h";
            return h.ToString("0.#") + " h";
        }

        /// <summary>The hub wheel ("Games") when it exists.</summary>
        public static GroupConfig LoadHubWheel()
        {
            try
            {
                string json = Path.Combine(GroupsRoot, "Games", "radial.json");
                if (File.Exists(json)) return FromJsonFile(json);
            }
            catch { }
            return null;
        }

        // ------------------------------------------------------------------
        // Helpers
        // ------------------------------------------------------------------
        public static List<List<ItemConfig>> SplitPages(List<ItemConfig> items, out int perPage)
        {
            perPage = items.Count <= 10 ? items.Count : 8;
            List<List<ItemConfig>> pages = new List<List<ItemConfig>>();
            for (int i = 0; i < items.Count; i += perPage)
            {
                int count = Math.Min(perPage, items.Count - i);
                pages.Add(items.GetRange(i, count));
            }
            if (pages.Count == 0) pages.Add(new List<ItemConfig>());
            return pages;
        }

        public static Color AccentColor(string hex)
        {
            try
            {
                object c = ColorConverter.ConvertFromString((hex ?? "").Trim());
                if (c != null) return (Color)c;
            }
            catch { }
            return Color.FromRgb(0xFF, 0x7A, 0x2E);
        }

        static string ValueStr(Dictionary<string, object> d, string key)
        {
            object v;
            if (d.TryGetValue(key, out v) && v != null) return v.ToString();
            return null;
        }

        static string ResolvePath(string baseDir, string path)
        {
            if (string.IsNullOrEmpty(path)) return null;
            try
            {
                if (Path.IsPathRooted(path)) return System.IO.Path.GetFullPath(path);
                return Path.Combine(baseDir, path);
            }
            catch { return path; }
        }

        static string CleanLabel(string fileName, string ext)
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
                label = System.IO.Path.GetFileNameWithoutExtension(fileName);
            }
            return string.IsNullOrEmpty(label) ? fileName : label;
        }

        static string LastSegment(string path)
        {
            try { return System.IO.Path.GetFileName(System.IO.Path.GetFullPath(path.TrimEnd('\\'))); }
            catch { return "Group"; }
        }

        public static void SortNatural(List<ItemConfig> items)
        {
            Comparison<ItemConfig> byLabel = delegate(ItemConfig a, ItemConfig b)
            {
                return Native.StrCmpLogicalW(a.Label, b.Label);
            };
            items.Sort(byLabel);
        }

        // Resolve a Windows shortcut to its real target (COM via reflection)
        public static string ShortcutTarget(string lnkPath)
        {
            try
            {
                Type t = Type.GetTypeFromProgID("WScript.Shell");
                if (t == null) return null;
                object shell = Activator.CreateInstance(t);
                object shortcut = t.InvokeMember("CreateShortcut",
                    System.Reflection.BindingFlags.InvokeMethod, null, shell,
                    new object[] { lnkPath });
                string target = (string)shortcut.GetType().InvokeMember("TargetPath",
                    System.Reflection.BindingFlags.GetProperty, null, shortcut, null);
                if (target != null && target.Length == 0) return null;
                return target;
            }
            catch { return null; }
        }

        public static bool IsHelperExecutable(string exePath)
        {
            if (string.IsNullOrEmpty(exePath)) return true;
            string fn = Path.GetFileName(exePath).ToLowerInvariant();
            return fn.Contains("unins") || fn.Contains("crash") || fn.Contains("report") ||
                   fn.Contains("setup") || fn.Contains("installer") || fn.Contains("touchup") ||
                   fn.Contains("cleanup") || fn.Contains("update") || fn.Contains("patch") ||
                   fn.Contains("redist") || fn.Contains("dxsetup") || fn.Contains("vcredist") ||
                   fn.Contains("easyanticheat") || fn.Contains("battleye") || fn.Contains("helper") ||
                   fn.Contains("agent");
        }

        public static string FindExecutableInFolder(string dir)
        {
            if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;
            try
            {
                var exes = Directory.GetFiles(dir, "*.exe", SearchOption.TopDirectoryOnly);
                var valid = exes.Where(e => !IsHelperExecutable(e)).ToArray();
                if (valid.Length > 0) return valid[0];
                foreach (var sub in Directory.GetDirectories(dir))
                {
                    var subExes = Directory.GetFiles(sub, "*.exe", SearchOption.TopDirectoryOnly);
                    var subValid = subExes.Where(e => !IsHelperExecutable(e)).ToArray();
                    if (subValid.Length > 0) return subValid[0];
                }
            }
            catch { }
            return null;
        }

        public static void Launch(ItemConfig item)
        {
            try
            {
                string targetPath = item.Path ?? "";

                // If targetPath is a directory, resolve the actual game executable inside it instead of opening Explorer
                if (!string.IsNullOrEmpty(targetPath) && Directory.Exists(targetPath))
                {
                    string realExe = FindExecutableInFolder(targetPath);
                    if (!string.IsNullOrEmpty(realExe))
                    {
                        targetPath = realExe;
                    }
                }

                if (string.IsNullOrEmpty(targetPath) ||
                    (!File.Exists(targetPath) &&
                     !targetPath.StartsWith("steam:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("com.epicgames.launcher:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("uplay:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("battlenet:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("origin:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("goggalaxy:", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase) &&
                     !targetPath.StartsWith("http", StringComparison.OrdinalIgnoreCase)))
                {
                    if (!string.IsNullOrEmpty(item.SteamAppId))
                    {
                        targetPath = "steam://rungameid/" + item.SteamAppId;
                    }
                    else
                    {
                        string clean = SteamMediaService.CleanGameTitle(item.Label);
                        if (SteamMediaService.AppIdCache.TryGetValue(clean, out var appId) && !string.IsNullOrEmpty(appId))
                        {
                            targetPath = "steam://rungameid/" + appId;
                        }
                    }
                }

                if (string.IsNullOrEmpty(targetPath) || (!File.Exists(targetPath) && !targetPath.Contains("://") && !targetPath.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase)))
                {
                    MessageBox("Could not start \"" + (item.Label ?? "item") + "\": valid launch executable or URI not found.", true);
                    return;
                }

                ProcessStartInfo psi = new ProcessStartInfo();
                psi.FileName = targetPath;
                psi.Arguments = item.Args ?? "";
                if (!string.IsNullOrEmpty(item.WorkingDir) && Directory.Exists(item.WorkingDir))
                    psi.WorkingDirectory = item.WorkingDir;
                else if (File.Exists(targetPath))
                    psi.WorkingDirectory = Path.GetDirectoryName(targetPath);
                psi.UseShellExecute = true;
                Process.Start(psi);
            }
            catch (Exception ex)
            {
                MessageBox("Could not start \"" + (item.Label ?? "item") + "\": " + ex.Message, true);
            }
        }

        public static void MessageBox(string message, bool warning)
        {
            System.Windows.MessageBox.Show(
                message,
                "Radial Launcher",
                System.Windows.MessageBoxButton.OK,
                warning ? System.Windows.MessageBoxImage.Warning : System.Windows.MessageBoxImage.Information);
        }
    }
}
