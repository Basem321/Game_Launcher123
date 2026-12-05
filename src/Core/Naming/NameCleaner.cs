using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace RadialLauncher.Core.Naming;

public static class NameCleaner
{
    private static readonly object _filterLock = new();
    private static bool _loaded;
    private static HashSet<string> _releaseGroups = new(StringComparer.OrdinalIgnoreCase);
    private static HashSet<string> _junkWords = new(StringComparer.OrdinalIgnoreCase);
    private static HashSet<string> _genericExeNames = new(StringComparer.OrdinalIgnoreCase);

    // Regex for version patterns: v1.0, v1.2.3, Build.1234.28, Update 5, Patch 2, etc.
    // Uses (^|[\s._\-\(\[\{]) because '_' is treated as \w by \b in regex
    private static readonly Regex VersionPattern = new(
        @"(?i)(^|[\s._\-\(\[\{])(v\d+([\._]\d+)*|build[\._\s]*\d+([\._]\d+)*|update[\._\s]*\d+([\._]\d+)*|patch[\._\s]*\d+([\._]\d+)*|version[\._\s]*\d+([\._]\d+)*)($|[\s._\-\)\]\}])",
        RegexOptions.Compiled);

    // Regex for multiple spaces
    private static readonly Regex MultiSpacePattern = new(@"\s+", RegexOptions.Compiled);

    static NameCleaner()
    {
        EnsureLoaded();
    }

    public static void EnsureLoaded()
    {
        if (_loaded) return;
        lock (_filterLock)
        {
            if (_loaded) return;
            LoadFilters();
            _loaded = true;
        }
    }

    private static void LoadFilters()
    {
        try
        {
            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            string path = Path.Combine(baseDir, "assets", "name_filters.json");
            if (!File.Exists(path))
            {
                path = Path.Combine(Directory.GetCurrentDirectory(), "assets", "name_filters.json");
            }

            if (File.Exists(path))
            {
                string json = File.ReadAllText(path);
                using var doc = JsonDocument.Parse(json);
                var root = doc.RootElement;

                if (root.TryGetProperty("releaseGroups", out var rgElem))
                {
                    _releaseGroups = new HashSet<string>(
                        rgElem.EnumerateArray().Select(x => x.GetString()).Where(x => !string.IsNullOrWhiteSpace(x))!,
                        StringComparer.OrdinalIgnoreCase);
                }

                if (root.TryGetProperty("junkWords", out var jwElem))
                {
                    _junkWords = new HashSet<string>(
                        jwElem.EnumerateArray().Select(x => x.GetString()).Where(x => !string.IsNullOrWhiteSpace(x))!,
                        StringComparer.OrdinalIgnoreCase);
                }

                if (root.TryGetProperty("genericExeNames", out var geElem))
                {
                    _genericExeNames = new HashSet<string>(
                        geElem.EnumerateArray().Select(x => x.GetString()).Where(x => !string.IsNullOrWhiteSpace(x))!,
                        StringComparer.OrdinalIgnoreCase);
                }
                return;
            }
        }
        catch { }

        // Fallback defaults in case json is inaccessible
        _releaseGroups = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "CODEX", "SKIDROW", "RELOADED", "CPY", "EMPRESS", "RUNE", "TENOKE", "FLT",
            "PLAZA", "FITGIRL", "DODI", "RAZOR1911", "HOODLUM", "GOLDBERG", "DARKSiDERS"
        };
        _junkWords = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "repack", "portable", "multi", "setup", "crack", "fixed", "edition", "goty",
            "deluxe", "ultimate", "definitive", "enhanced", "remastered", "remaster"
        };
        _genericExeNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "game", "launcher", "start", "play", "main", "shipping", "bin", "app", "client", "win64", "win32", "boot"
        };
    }

    /// <summary>
    /// Cleans a game name or folder name:
    /// - Strips bracketed text [...] and (...)
    /// - Converts '.' and '_' to spaces
    /// - Strips version and build numbers (v1.2.3, Build 123, Update 5)
    /// - Strips release groups and junk keywords as whole words
    /// - Strips symbols like ™, ®, ©
    /// - Trims and normalizes whitespace
    /// </summary>
    public static string Clean(string rawName)
    {
        if (string.IsNullOrWhiteSpace(rawName)) return string.Empty;
        EnsureLoaded();

        string s = rawName;

        // 1. Strip bracketed blocks: [CODEX], (2020), etc.
        s = StripBracketedBlocks(s);

        // 2. Remove version numbers: v1.0, Build.1234.28, Update 5, etc. (before dot/underscore replacement)
        s = VersionPattern.Replace(s, " ");

        // 3. Convert '.' and '_' to spaces
        s = s.Replace('.', ' ').Replace('_', ' ');

        // 4. Remove ™, ®, ©
        s = s.Replace("™", "").Replace("®", "").Replace("©", "");

        // 5. Tokenize words, removing release groups, junk words, and stray symbols
        var tokens = s.Split(new[] { ' ', '-', '—', '/', '\\' }, StringSplitOptions.RemoveEmptyEntries);
        var keptTokens = new List<string>();

        foreach (var token in tokens)
        {
            var cleanedToken = token.Trim('-', ':', ';', ',', '|', '+', '~');
            if (string.IsNullOrWhiteSpace(cleanedToken)) continue;

            if (_releaseGroups.Contains(cleanedToken)) continue;
            if (_junkWords.Contains(cleanedToken)) continue;

            keptTokens.Add(cleanedToken);
        }

        string result = string.Join(" ", keptTokens);

        // 6. Clean multiple spaces and trim
        result = MultiSpacePattern.Replace(result, " ").Trim(' ', '-', ':', ';', ',', '|');
        return result;
    }

    private static string StripBracketedBlocks(string value)
    {
        var stack = new Stack<(char Close, int Start)>();
        var blocks = new List<(int Start, int End)>();
        for (int i = 0; i < value.Length; i++)
        {
            char close = value[i] switch
            {
                '[' => ']',
                '(' => ')',
                '{' => '}',
                _ => '\0'
            };
            if (close != '\0')
            {
                stack.Push((close, i));
                continue;
            }

            if (stack.Count > 0 && value[i] == stack.Peek().Close)
            {
                var open = stack.Pop();
                if (stack.Count == 0)
                    blocks.Add((open.Start, i));
            }
        }

        if (blocks.Count == 0) return value;
        blocks.Sort((left, right) => left.Start.CompareTo(right.Start));
        var result = new System.Text.StringBuilder(value.Length);
        int blockIndex = 0;
        for (int i = 0; i < value.Length; i++)
        {
            if (blockIndex < blocks.Count && i == blocks[blockIndex].Start)
            {
                result.Append(' ');
                i = blocks[blockIndex].End;
                blockIndex++;
            }
            else
            {
                result.Append(value[i]);
            }
        }
        return result.ToString();
    }

    /// <summary>
    /// Checks if an exe file name (e.g. "launcher.exe", "Game.exe") is too generic to identify the game.
    /// </summary>
    public static bool IsGenericExeName(string exeName)
    {
        if (string.IsNullOrWhiteSpace(exeName)) return true;
        EnsureLoaded();

        string name = Path.GetFileNameWithoutExtension(exeName).Trim();
        if (name.Length <= 2) return true;

        if (_genericExeNames.Contains(name)) return true;

        // Check if starts or ends with generic patterns like "launcher", "shipping", etc.
        string lower = name.ToLowerInvariant();
        if (lower.EndsWith("shipping") || lower.EndsWith("-shipping") || lower.EndsWith("_shipping"))
            return true;

        return false;
    }

    /// <summary>
    /// Computes Normalized Levenshtein similarity between two strings (0.0 = completely different, 1.0 = identical).
    /// </summary>
    public static double LevenshteinSimilarity(string source, string target)
    {
        if (string.IsNullOrWhiteSpace(source) && string.IsNullOrWhiteSpace(target)) return 1.0;
        if (string.IsNullOrWhiteSpace(source) || string.IsNullOrWhiteSpace(target)) return 0.0;

        string s = CleanForSimilarity(source);
        string t = CleanForSimilarity(target);

        if (string.Equals(s, t, StringComparison.OrdinalIgnoreCase)) return 1.0;

        int n = s.Length;
        int m = t.Length;
        if (n == 0 || m == 0) return 0.0;

        int[,] d = new int[n + 1, m + 1];

        for (int i = 0; i <= n; i++) d[i, 0] = i;
        for (int j = 0; j <= m; j++) d[0, j] = j;

        for (int i = 1; i <= n; i++)
        {
            for (int j = 1; j <= m; j++)
            {
                int cost = (char.ToLowerInvariant(s[i - 1]) == char.ToLowerInvariant(t[j - 1])) ? 0 : 1;
                d[i, j] = Math.Min(
                    Math.Min(d[i - 1, j] + 1, d[i, j - 1] + 1),
                    d[i - 1, j - 1] + cost);
            }
        }

        int distance = d[n, m];
        int maxLen = Math.Max(n, m);
        return 1.0 - ((double)distance / maxLen);
    }

    private static string CleanForSimilarity(string s)
    {
        if (string.IsNullOrWhiteSpace(s)) return string.Empty;
        var chars = s.Where(c => char.IsLetterOrDigit(c) || char.IsWhiteSpace(c)).ToArray();
        return MultiSpacePattern.Replace(new string(chars).ToLowerInvariant(), " ").Trim();
    }
}
