#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery;

public record ResolutionResult(
    string? AppId,
    string DisplayName,
    double Confidence,
    string Method
);

public record SteamSearchResult(
    string AppId,
    string Name,
    string CapsuleUrl
);

public static class SteamIdResolver
{
    private static readonly HttpClient _http = new() { Timeout = TimeSpan.FromSeconds(8) };
    private static readonly object _fileLock = new();

    private static readonly string AppDataDir = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher");
    private static readonly string OverridesPath = Path.Combine(AppDataDir, "overrides.json");
    private static readonly string CachePath = Path.Combine(AppDataDir, "steam_resolution_cache.json");

    public static readonly TimeSpan PositiveMatchTtl = TimeSpan.FromDays(30);
    public static readonly TimeSpan NegativeMatchTtl = TimeSpan.FromDays(3);

    public class OverrideEntry
    {
        public string AppId { get; set; } = "";
        public string DisplayName { get; set; } = "";
        public string IgdbGameId { get; set; } = "";
        public string SteamGridDbGameId { get; set; } = "";
    }

    /// <summary>Steam's placeholder "Spacewar" AppID. It ships with the client as a sandbox entry,
    /// so it must never be trusted as a real match for an installed game.</summary>
    public const string UntrustedPlaceholderAppId = "480";

    public static bool IsUntrustedAppId(string? appId) =>
        string.Equals(appId?.Trim(), UntrustedPlaceholderAppId, StringComparison.Ordinal);

    private static ConcurrentDictionary<string, OverrideEntry> _overrides = new(StringComparer.OrdinalIgnoreCase);
    private static ConcurrentDictionary<string, CachedResolution> _cache = new(StringComparer.OrdinalIgnoreCase);
    private static bool _initialized;

    private static readonly Regex IniAppIdPattern = new(
        @"^\s*(appid|AppId)\s*=\s*(\d+)",
        RegexOptions.IgnoreCase | RegexOptions.Multiline | RegexOptions.Compiled);

    public class CachedResolution
    {
        public string? AppId { get; set; }
        public string DisplayName { get; set; } = "";
        public double Confidence { get; set; }
        public string Method { get; set; } = "";
        public DateTime CachedAt { get; set; } = DateTime.UtcNow;
        public int ResolverVersion { get; set; }
    }

    private const int CurrentResolverVersion = 2;

    public static void Initialize()
    {
        if (_initialized) return;
        lock (_fileLock)
        {
            if (_initialized) return;
            LoadOverrides();
            LoadCache();
            _initialized = true;
        }
    }

    private static void LoadOverrides()
    {
        try
        {
            if (File.Exists(OverridesPath))
            {
                string json = File.ReadAllText(OverridesPath);
                using var doc = JsonDocument.Parse(json);
                var dict = new ConcurrentDictionary<string, OverrideEntry>(StringComparer.OrdinalIgnoreCase);
                foreach (var prop in doc.RootElement.EnumerateObject())
                {
                    if (prop.Value.ValueKind == JsonValueKind.String)
                    {
                        dict[prop.Name] = new OverrideEntry { AppId = prop.Value.GetString() ?? "" };
                    }
                    else if (prop.Value.ValueKind == JsonValueKind.Object)
                    {
                        string appId = prop.Value.TryGetProperty("AppId", out var a) ? a.GetString() ?? "" : "";
                        string name = prop.Value.TryGetProperty("DisplayName", out var d) ? d.GetString() ?? "" : "";
                        string igdbId = prop.Value.TryGetProperty("IgdbGameId", out var i) ? i.GetString() ?? "" : "";
                        string sgdbId = prop.Value.TryGetProperty("SteamGridDbGameId", out var s) ? s.GetString() ?? "" : "";
                        dict[prop.Name] = new OverrideEntry
                        {
                            AppId = appId,
                            DisplayName = name,
                            IgdbGameId = igdbId,
                            SteamGridDbGameId = sgdbId
                        };
                    }
                }
                _overrides = dict;
            }
        }
        catch { }
    }

    public static OverrideEntry? TryGetOverride(string uniqueId)
    {
        Initialize();
        return !string.IsNullOrWhiteSpace(uniqueId) &&
               _overrides.TryGetValue(uniqueId, out var entry) &&
               (!string.IsNullOrWhiteSpace(entry.AppId) ||
                !string.IsNullOrWhiteSpace(entry.IgdbGameId) ||
                !string.IsNullOrWhiteSpace(entry.SteamGridDbGameId))
            ? entry
            : null;
    }

    /// <summary>Stores a manual IGDB / SteamGridDB override chosen in "Fix match".
    /// Steam AppId overrides keep using SetOverride.</summary>
    public static void SetMediaOverride(string uniqueId, string? igdbGameId, string? steamGridDbGameId, string displayName = "")
    {
        if (string.IsNullOrWhiteSpace(uniqueId)) return;
        if (string.IsNullOrWhiteSpace(igdbGameId) && string.IsNullOrWhiteSpace(steamGridDbGameId)) return;

        Initialize();
        var entry = _overrides.TryGetValue(uniqueId, out var existing)
            ? existing
            : new OverrideEntry();
        if (!string.IsNullOrWhiteSpace(igdbGameId)) entry.IgdbGameId = igdbGameId.Trim();
        if (!string.IsNullOrWhiteSpace(steamGridDbGameId)) entry.SteamGridDbGameId = steamGridDbGameId.Trim();
        if (!string.IsNullOrWhiteSpace(displayName)) entry.DisplayName = displayName.Trim();
        _overrides[uniqueId] = entry;

        lock (_fileLock)
        {
            try
            {
                Directory.CreateDirectory(AppDataDir);
                string json = JsonSerializer.Serialize(_overrides, new JsonSerializerOptions { WriteIndented = true });
                File.WriteAllText(OverridesPath, json);
            }
            catch { }
        }
    }

    public static void SetOverride(string uniqueId, string appId, string displayName = "")
    {
        if (string.IsNullOrWhiteSpace(uniqueId) || string.IsNullOrWhiteSpace(appId)) return;
        string cleanAppId = appId.Trim();
        if (!long.TryParse(cleanAppId, out long numericId) || numericId <= 0) return;
        if (IsUntrustedAppId(cleanAppId)) return; // 480 = Spacewar placeholder, never trusted

        Initialize();

        _overrides[uniqueId] = new OverrideEntry
        {
            AppId = cleanAppId,
            DisplayName = !string.IsNullOrWhiteSpace(displayName) ? displayName.Trim() : ""
        };

        lock (_fileLock)
        {
            try
            {
                Directory.CreateDirectory(AppDataDir);
                string json = JsonSerializer.Serialize(_overrides, new JsonSerializerOptions { WriteIndented = true });
                File.WriteAllText(OverridesPath, json);
            }
            catch { }
        }

        // Also update resolution cache
        _cache[uniqueId] = new CachedResolution
        {
            AppId = cleanAppId,
            DisplayName = !string.IsNullOrWhiteSpace(displayName) ? displayName.Trim() : uniqueId,
            Confidence = 1.0,
            Method = "ManualOverride",
            CachedAt = DateTime.UtcNow,
            ResolverVersion = CurrentResolverVersion
        };
        SaveCache();
    }

    private static void LoadCache()
    {
        try
        {
            if (File.Exists(CachePath))
            {
                string json = File.ReadAllText(CachePath);
                var dict = JsonSerializer.Deserialize<Dictionary<string, CachedResolution>>(json);
                if (dict != null)
                {
                    _cache = new ConcurrentDictionary<string, CachedResolution>(dict, StringComparer.OrdinalIgnoreCase);
                }
            }
        }
        catch { }
    }

    private static void SaveCache()
    {
        lock (_fileLock)
        {
            try
            {
                Directory.CreateDirectory(AppDataDir);
                string json = JsonSerializer.Serialize(_cache, new JsonSerializerOptions { WriteIndented = true });
                File.WriteAllText(CachePath, json);
            }
            catch { }
        }
    }

    /// <summary>
    /// Resolves Steam AppID for a detected game following strict priority order:
    /// 1. Manual Overrides (overrides.json)
    /// 2. Resolution Cache (steam_resolution_cache.json)
    /// 3. Step A: Emulator config files (steam_appid.txt, steam_emu.ini, etc.)
    /// 4. Step B & C: Candidate name extraction & NameCleaner
    /// 5. Step D: Steam storesearch with Levenshtein similarity >= 0.80 & appdetails validation
    /// 6. Step E: No forced match, return clean name with 0.0 confidence
    /// </summary>
    public static async Task<ResolutionResult> ResolveAsync(DetectedGame game, CancellationToken ct)
    {
        Initialize();

        string origName = game.Name ?? "";
        string uniqueId = game.UniqueId ?? "";

        // 1. Manual Override check
        if (_overrides.TryGetValue(uniqueId, out var manualEntry) && !string.IsNullOrWhiteSpace(manualEntry.AppId))
        {
            string chosenName = !string.IsNullOrWhiteSpace(manualEntry.DisplayName) ? manualEntry.DisplayName : origName;
            var res = new ResolutionResult(manualEntry.AppId, chosenName, 1.0, "ManualOverride");
            LogResult(origName, chosenName, res);
            return res;
        }

        // 2. Cache check with TTL expiration
        if (_cache.TryGetValue(uniqueId, out var cached) && cached != null)
        {
            if (cached.ResolverVersion != CurrentResolverVersion)
            {
                _cache.TryRemove(uniqueId, out _);
            }
            else
            {
                var age = DateTime.UtcNow - cached.CachedAt;
                var ttl = (!string.IsNullOrEmpty(cached.AppId) && cached.AppId != "0" && cached.Method != "Unmatched")
                    ? PositiveMatchTtl
                    : NegativeMatchTtl;

                if (age < ttl)
                {
                    var res = new ResolutionResult(cached.AppId, cached.DisplayName, cached.Confidence, cached.Method);
                    return res;
                }
                else
                {
                    // Expired: purge so it can be retried
                    _cache.TryRemove(uniqueId, out _);
                }
            }
        }

        // 3. If game already has a Steam AppID from its official provider.
        if (game.Source.Equals("Steam", StringComparison.OrdinalIgnoreCase) &&
            !string.IsNullOrWhiteSpace(game.SteamAppId) &&
            !IsUntrustedAppId(game.SteamAppId) &&
            long.TryParse(game.SteamAppId, out long manifestId) && manifestId > 0)
        {
            var res = new ResolutionResult(game.SteamAppId, origName, 1.0, "SteamManifest");
            CacheAndLog(uniqueId, origName, origName, res);
            return res;
        }

        // 4. Step A: Check for emulator config files
        var emuResult = await TryResolveFromEmulatorFilesAsync(game, ct);
        if (emuResult != null)
        {
            CacheAndLog(uniqueId, origName, emuResult.DisplayName, emuResult);
            return emuResult;
        }

        // 5. Step B: Candidate Name extraction (in priority order)
        var candidates = GetNameCandidates(game);

        foreach (var candidate in candidates)
        {
            ct.ThrowIfCancellationRequested();

            // Step C: Clean name via NameCleaner
            string cleaned = NameCleaner.Clean(candidate);
            if (string.IsNullOrWhiteSpace(cleaned) || cleaned.Length < 2) continue;

            // Step D: Search Steam store with Levenshtein similarity
            var matchResult = await TryMatchViaSteamSearchAsync(cleaned, ct);
            if (matchResult != null)
            {
                CacheAndLog(uniqueId, origName, cleaned, matchResult);
                return matchResult;
            }
        }

        // 6. Step E: No match >= 0.80 -> do NOT force a match
        string fallbackClean;
        if (!string.IsNullOrWhiteSpace(game.Name))
        {
            fallbackClean = NameCleaner.Clean(game.Name);
        }
        else
        {
            fallbackClean = NameCleaner.Clean(candidates.FirstOrDefault() ?? origName);
        }
        if (string.IsNullOrWhiteSpace(fallbackClean)) fallbackClean = origName;

        var unmatched = new ResolutionResult(null, fallbackClean, 0.0, "Unmatched");
        CacheAndLog(uniqueId, origName, fallbackClean, unmatched);
        return unmatched;
    }

    private static List<string> GetNameCandidates(DetectedGame game)
    {
        var candidates = new List<string>();

        // Prefer the detected display name, then generic install metadata.
        if (!string.IsNullOrWhiteSpace(game.Name))
        {
            candidates.Add(game.Name);
        }

        // 1. Folder name (from InstallDir or parent of ExePath, skipping generic dirs like 'live', 'bin', 'version-xxx')
        string? folderName = GetMeaningfulFolderName(game.InstallDir);
        if (string.IsNullOrWhiteSpace(folderName) && !string.IsNullOrWhiteSpace(game.ExePath))
        {
            folderName = GetMeaningfulFolderName(Path.GetDirectoryName(game.ExePath));
        }
        if (!string.IsNullOrWhiteSpace(folderName))
            candidates.Add(folderName);

        // 2. ProductName then FileDescription from FileVersionInfo
        if (!string.IsNullOrWhiteSpace(game.ExePath) && File.Exists(game.ExePath))
        {
            try
            {
                var vi = FileVersionInfo.GetVersionInfo(game.ExePath);
                if (TitleSanity.IsSaneName(vi.ProductName) &&
                    !string.IsNullOrWhiteSpace(vi.ProductName) &&
                    !vi.ProductName.Equals("Windows", StringComparison.OrdinalIgnoreCase))
                {
                    candidates.Add(vi.ProductName);
                }
                if (TitleSanity.IsSaneName(vi.FileDescription))
                {
                    candidates.Add(vi.FileDescription ?? "");
                }
            }
            catch { }
        }

        // 3. Exe name without extension (if not generic and not a junk title)
        if (!string.IsNullOrWhiteSpace(game.ExePath))
        {
            string exeName = Path.GetFileNameWithoutExtension(game.ExePath);
            if (!NameCleaner.IsGenericExeName(exeName) && TitleSanity.IsSaneName(exeName))
            {
                candidates.Add(exeName);
            }
        }

        return candidates.Distinct(StringComparer.OrdinalIgnoreCase).ToList();
    }

    private static string? GetMeaningfulFolderName(string? dir)
    {
        if (string.IsNullOrWhiteSpace(dir)) return null;
        try
        {
            var di = new DirectoryInfo(dir.TrimEnd('\\', '/'));
            while (di != null && di.Exists)
            {
                string name = di.Name;
                if (!IsGenericDirectoryName(name))
                    return name;
                di = di.Parent;
            }
        }
        catch { }
        return null;
    }

    private static bool IsGenericDirectoryName(string name)
    {
        if (string.IsNullOrWhiteSpace(name)) return true;
        string lower = name.ToLowerInvariant();
        if (lower.StartsWith("version-") || lower.StartsWith("versions")) return true;
        return lower is "live" or "bin" or "win64" or "win32" or "x64" or "x86" or "release" or "dist" or "content" or "game";
    }

    private static async Task<ResolutionResult?> TryResolveFromEmulatorFilesAsync(DetectedGame game, CancellationToken ct)
    {
        var dirsToCheck = new List<string>();

        if (!string.IsNullOrWhiteSpace(game.ExePath) && File.Exists(game.ExePath))
        {
            string exeDir = Path.GetDirectoryName(game.ExePath) ?? "";
            if (Directory.Exists(exeDir))
            {
                dirsToCheck.Add(exeDir);
                dirsToCheck.Add(Path.Combine(exeDir, "steam_settings"));
                var parent = Directory.GetParent(exeDir);
                if (parent != null && parent.Exists) dirsToCheck.Add(parent.FullName);
            }
        }

        if (!string.IsNullOrWhiteSpace(game.InstallDir) && Directory.Exists(game.InstallDir))
        {
            dirsToCheck.Add(game.InstallDir);
            dirsToCheck.Add(Path.Combine(game.InstallDir, "steam_settings"));
        }

        string[] targetFiles = { "steam_appid.txt", "steam_emu.ini", "ColdClientLoader.ini", "cream_api.ini", "configs.app.ini" };

        foreach (var dir in dirsToCheck.Distinct(StringComparer.OrdinalIgnoreCase))
        {
            if (!Directory.Exists(dir)) continue;

            foreach (var tf in targetFiles)
            {
                ct.ThrowIfCancellationRequested();
                string fullPath = Path.Combine(dir, tf);
                if (!File.Exists(fullPath)) continue;

                int? foundAppId = ReadAppIdFromFile(fullPath, tf);
                if (foundAppId.HasValue && foundAppId.Value > 0)
                {
                    string appIdStr = foundAppId.Value.ToString();
                    if (IsUntrustedAppId(appIdStr)) continue; // 480 = Spacewar placeholder
                    // Verify with Steam appdetails
                    var appInfo = await QuerySteamAppDetailsAsync(appIdStr, ct);
                    if (appInfo != null && appInfo.Value.isGame)
                    {
                        return new ResolutionResult(appIdStr, appInfo.Value.name, 1.0, "EmulatorConfig");
                    }
                }
            }
        }

        return null;
    }

    private static int? ReadAppIdFromFile(string path, string filename)
    {
        try
        {
            string content = File.ReadAllText(path);

            if (filename.Equals("steam_appid.txt", StringComparison.OrdinalIgnoreCase))
            {
                var match = Regex.Match(content.Trim(), @"^\d+");
                if (match.Success && int.TryParse(match.Value, out int id)) return id;
            }
            else
            {
                var match = IniAppIdPattern.Match(content);
                if (match.Success && int.TryParse(match.Groups[2].Value, out int id)) return id;
            }
        }
        catch { }
        return null;
    }

    private static async Task<ResolutionResult?> TryMatchViaSteamSearchAsync(string cleanedName, CancellationToken ct)
    {
        try
        {
            string url = $"https://store.steampowered.com/api/storesearch/?term={Uri.EscapeDataString(cleanedName)}&l=english&cc=us";
            using var req = new HttpRequestMessage(HttpMethod.Get, url);
            req.Headers.Add("User-Agent", "RadialLauncher/2.0");

            var resp = await _http.SendAsync(req, ct);
            if (!resp.IsSuccessStatusCode) return null;

            string json = await resp.Content.ReadAsStringAsync(ct);
            using var doc = JsonDocument.Parse(json);

            if (!doc.RootElement.TryGetProperty("items", out var items) || items.GetArrayLength() == 0)
                return null;

            double highestSim = 0.0;
            string? bestAppId = null;
            string bestName = "";

            foreach (var item in items.EnumerateArray())
            {
                if (!item.TryGetProperty("id", out var idProp)) continue;
                string appId = idProp.GetInt32().ToString();
                if (IsUntrustedAppId(appId)) continue; // 480 = Spacewar placeholder

                string name = item.TryGetProperty("name", out var nProp) ? nProp.GetString() ?? "" : "";
                if (string.IsNullOrWhiteSpace(name)) continue;

                double sim = NameCleaner.LevenshteinSimilarity(cleanedName, name);

                if (sim > highestSim)
                {
                    highestSim = sim;
                    bestAppId = appId;
                    bestName = name;
                }
            }

            // Accept highest only if >= 0.80
            if (highestSim >= 0.80 && !string.IsNullOrEmpty(bestAppId))
            {
                // Verify that appdetails.data.type == "game"
                var appInfo = await QuerySteamAppDetailsAsync(bestAppId, ct);
                if (appInfo != null && appInfo.Value.isGame)
                {
                    return new ResolutionResult(bestAppId, appInfo.Value.name, highestSim, "SteamStoreSearch");
                }
            }
        }
        catch { }

        return null;
    }

    public static async Task<List<SteamSearchResult>> SearchSteamAsync(string query, CancellationToken ct)
    {
        var results = new List<SteamSearchResult>();
        if (string.IsNullOrWhiteSpace(query)) return results;

        try
        {
            string clean = NameCleaner.Clean(query);
            string url = $"https://store.steampowered.com/api/storesearch/?term={Uri.EscapeDataString(clean)}&l=english&cc=us";
            using var req = new HttpRequestMessage(HttpMethod.Get, url);
            req.Headers.Add("User-Agent", "RadialLauncher/2.0");

            var resp = await _http.SendAsync(req, ct);
            if (!resp.IsSuccessStatusCode) return results;

            string json = await resp.Content.ReadAsStringAsync(ct);
            using var doc = JsonDocument.Parse(json);

            if (doc.RootElement.TryGetProperty("items", out var items))
            {
                foreach (var item in items.EnumerateArray())
                {
                    if (!item.TryGetProperty("id", out var idProp)) continue;
                    string appId = idProp.GetInt32().ToString();
                    string name = item.TryGetProperty("name", out var nProp) ? nProp.GetString() ?? "" : "";
                    string capsule = $"https://cdn.akamai.steamstatic.com/steam/apps/{appId}/header.jpg";

                    results.Add(new SteamSearchResult(appId, name, capsule));
                }
            }
        }
        catch { }

        return results;
    }

    private static async Task<(bool isGame, string name)?> QuerySteamAppDetailsAsync(string appId, CancellationToken ct)
    {
        try
        {
            string url = $"https://store.steampowered.com/api/appdetails?appids={appId}";
            using var req = new HttpRequestMessage(HttpMethod.Get, url);
            req.Headers.Add("User-Agent", "RadialLauncher/2.0");

            var resp = await _http.SendAsync(req, ct);
            if (!resp.IsSuccessStatusCode) return null;

            string json = await resp.Content.ReadAsStringAsync(ct);
            using var doc = JsonDocument.Parse(json);

            if (doc.RootElement.TryGetProperty(appId, out var appObj) &&
                appObj.TryGetProperty("success", out var succ) && succ.GetBoolean() &&
                appObj.TryGetProperty("data", out var data))
            {
                string type = data.TryGetProperty("type", out var tProp) ? tProp.GetString() ?? "" : "";
                string name = data.TryGetProperty("name", out var nProp) ? nProp.GetString() ?? "" : "";
                bool isGame = type.Equals("game", StringComparison.OrdinalIgnoreCase);
                return (isGame, name);
            }
        }
        catch { }
        return null;
    }

    private static void CacheAndLog(string uniqueId, string origName, string cleanName, ResolutionResult res)
    {
        _cache[uniqueId] = new CachedResolution
        {
            AppId = res.AppId,
            DisplayName = res.DisplayName,
            Confidence = res.Confidence,
            Method = res.Method,
            CachedAt = DateTime.UtcNow,
            ResolverVersion = CurrentResolverVersion
        };
        SaveCache();

        LogResult(origName, cleanName, res);
    }

    private static void LogResult(string origName, string cleanName, ResolutionResult res)
    {
        string matchedStr = !string.IsNullOrEmpty(res.AppId) ? $"{res.AppId} ({res.DisplayName})" : "None";
        GameDiscoveryService.Log(
            $"[SteamIdResolver] Game: '{origName}' -> Clean: '{cleanName}' -> Matched: {matchedStr} via {res.Method} ({res.Confidence:P0})");
    }
}
