using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.Discovery;

public static class GameDiscoveryService
{
    // Path constants
    static IAppPaths _paths = AppPaths.Default;
    static string AppDataDir => _paths.AppDataDir;
    static string LibraryCachePath => Path.Combine(AppDataDir, "library.json");
    static string HiddenGamesPath => Path.Combine(AppDataDir, "hidden.json");
    static string LogDir => _paths.LogsDir;

    // Event when library changes
    public static event Action LibraryChanged;

    // Event when discovery progress updates (0..100%, status text)
    public static event Action<int, string> ScanProgress;
    public static bool IsFirstRun { get; private set; }

    // Synchronization for rescans
    static readonly SemaphoreSlim _scanSemaphore = new(1, 1);
    static long _latestScanRequestId = 0;
    static CancellationTokenSource _currentScanCts;
    static CancellationTokenSource _currentResolveCts;

    // Current discovered library
    static List<DetectedGame> _library = new();
    static readonly object _lock = new();

    // All providers (populated in Initialize)
    static List<IGameProvider> _providers = new();

    // FileSystemWatchers
    static readonly List<FileSystemWatcher> _watchers = new();
    static readonly HashSet<string> _watcherKeys = new(StringComparer.OrdinalIgnoreCase);
    static readonly object _watchersLock = new();

    // Debounce timer for watcher events
    static System.Threading.Timer _debounceTimer;
    static readonly object _debounceLock = new();
    static volatile bool _initialized;

    // Source priority for dedup (lower = higher priority)
    static readonly Dictionary<string, int> SourcePriority = new(StringComparer.OrdinalIgnoreCase)
    {
        ["Steam"] = 0,
        ["Epic"] = 1,
        ["GOG"] = 2,
        ["Xbox"] = 3,
        ["EA"] = 4,
        ["Ubisoft"] = 5,
        ["Battle.net"] = 6,
        ["Registry"] = 7,
        ["FolderScan"] = 8,
        ["Manual"] = 9,
    };

    /// <summary>
    /// Bump when the DetectedGame payload gains fields that matter (v2 added RawName).
    /// A cache written by an older schema is ignored so the next launch performs a full
    /// rescan and fills the new field for every existing game.
    /// </summary>
    public const int LibrarySchemaVersion = 2;

    static readonly JsonSerializerOptions JsonOpts = new()
    {
        WriteIndented = true,
        PropertyNameCaseInsensitive = true,
    };

    /// <summary>
    /// Initialize the discovery service: register providers, load cache, start background scan, setup watchers.
    /// </summary>
    public static void Initialize(bool forceRescan = false, IAppPaths paths = null)
    {
        if (paths != null)
            _paths = paths;
        if (_initialized && !forceRescan) return;
        _initialized = true;

        try
        {
            // Create directories
            Directory.CreateDirectory(AppDataDir);
            Directory.CreateDirectory(LogDir);
        }
        catch (Exception ex)
        {
            Log($"Failed to create directories: {ex.Message}");
        }

        // Register all providers
        _providers = new List<IGameProvider>
        {
            new Providers.SteamProvider(),
            new Providers.EpicProvider(),
            new Providers.GogProvider(),
            new Providers.XboxProvider(),
            new Providers.EAProvider(),
            new Providers.UbisoftProvider(),
            new Providers.BattleNetProvider(),
            new Providers.RegistryProvider(),
            new Providers.FolderScanProvider(),
            new Providers.ManualProvider(),
        };

        Log($"Initialized with {_providers.Count} providers.");

        if (forceRescan)
        {
            IsFirstRun = true;
        }
        else
        {
            // Load cached library for immediate instant startup
            LoadCache();
            if (_library.Count == 0)
            {
                IsFirstRun = true;
            }
            else
            {
                // Background rescan to discover newly added games without blocking the UI
                Task.Run(async () =>
                {
                    try
                    {
                        await Task.Delay(1200);
                        await RescanAsync(CancellationToken.None);
                    }
                    catch { }
                });
            }
        }

        // Setup FileSystemWatchers
        SetupWatchers();
    }

    /// <summary>
    /// Returns current library snapshot.
    /// </summary>
    public static IReadOnlyList<DetectedGame> GetLibrary()
    {
        lock (_lock)
        {
            return _library.ToList().AsReadOnly();
        }
    }

    /// <summary>
    /// Full rescan from all providers with safe concurrency coordination.
    /// </summary>
    public static async Task<IReadOnlyList<DetectedGame>> RescanAsync(CancellationToken ct)
    {
        long myScanId = Interlocked.Increment(ref _latestScanRequestId);
        CancellationTokenSource linkedCts;

        lock (_lock)
        {
            try { _currentScanCts?.Cancel(); } catch { }
            try { _currentResolveCts?.Cancel(); } catch { }
            _currentScanCts = CancellationTokenSource.CreateLinkedTokenSource(ct);
            linkedCts = _currentScanCts;
        }

        bool semaphoreAcquired = false;
        try
        {
            await _scanSemaphore.WaitAsync(linkedCts.Token);
            semaphoreAcquired = true;

            // If a newer scan request was made while waiting for the lock, yield
            if (myScanId < Interlocked.Read(ref _latestScanRequestId))
            {
                Log($"Scan {myScanId} superseded by newer scan request {Interlocked.Read(ref _latestScanRequestId)}.");
                return GetLibrary();
            }

            Log($"Starting full rescan (scanId={myScanId})...");
            var scan = await RunAllProvidersAsync(linkedCts.Token);

            if (linkedCts.Token.IsCancellationRequested || myScanId < Interlocked.Read(ref _latestScanRequestId))
            {
                Log($"Scan {myScanId} results discarded because newer scan is active or scan was cancelled.");
                return GetLibrary();
            }

            List<DetectedGame> results;
            lock (_lock)
            {
                results = MergePreservingFailedProviderGames(scan.Games, _library, scan.FailedProviders);
                _library = results;
            }
            if (scan.FailedProviders.Count > 0)
                Log($"Retained cached games for failed providers: {string.Join(", ", scan.FailedProviders)}");
            SaveCache();
            Log($"Rescan complete (scanId={myScanId}). {results.Count} games in library.");

            try { LibraryChanged?.Invoke(); }
            catch (Exception ex) { Log($"LibraryChanged event handler error: {ex.Message}"); }

            StartMetadataResolution(results, myScanId);

            return results.AsReadOnly();
        }
        catch (OperationCanceledException)
        {
            Log($"Scan {myScanId} cancelled before publishing results.");
            return GetLibrary();
        }
        catch (Exception ex)
        {
            Log($"Rescan error (scanId={myScanId}): {ex.Message}");
            return GetLibrary();
        }
        finally
        {
            if (semaphoreAcquired)
                _scanSemaphore.Release();
            lock (_lock)
            {
                if (ReferenceEquals(_currentScanCts, linkedCts))
                    _currentScanCts = null;
            }
            linkedCts.Dispose();
        }
    }

    /// <summary>
    /// Hide a detected game by its UniqueId.
    /// </summary>
    public static void HideGame(string uniqueId)
    {
        try
        {
            if (string.IsNullOrWhiteSpace(uniqueId))
                return;

            var hidden = LoadHiddenIds();
            if (!hidden.Contains(uniqueId))
            {
                hidden.Add(uniqueId);
                SaveHiddenIds(hidden);
            }

            // Remove from current library
            lock (_lock)
            {
                _library.RemoveAll(g => g.UniqueId == uniqueId);
            }

            SaveCache();
            Log($"Hidden game: {uniqueId}");
            try { LibraryChanged?.Invoke(); }
            catch (Exception ex) { Log($"LibraryChanged event handler error: {ex.Message}"); }
        }
        catch (Exception ex)
        {
            Log($"HideGame error: {ex.Message}");
        }
    }

    /// <summary>
    /// Applies the Spacewar/placeholder filter and the cached "not a game" verdicts
    /// (Steam AND IGDB answered unknown) to the live library without a full provider
    /// rescan. Saves the cache and fires LibraryChanged when something was removed.
    /// Returns the number of titles removed.
    /// </summary>
    public static int EnforceIdentityGate()
    {
        int removed = 0;
        lock (_lock)
        {
            if (_library.Count == 0) return 0;
            int before = _library.Count;
            _library = _library.Where(g =>
                !GameIdentityGate.IsPlaceholderTitle(g.Name, g.SteamAppId) &&
                (string.IsNullOrWhiteSpace(g.UniqueId) ||
                 g.UniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase) ||
                 !MediaFailureCache.IsBlocked(g.UniqueId, GameIdentityGate.GateSource, out _)))
                .ToList();
            removed = before - _library.Count;
        }
        if (removed == 0) return 0;

        SaveCache();
        Log($"Identity gate removed {removed} title(s) unknown to both Steam and IGDB.");
        try { LibraryChanged?.Invoke(); }
        catch (Exception ex) { Log($"LibraryChanged event handler error: {ex.Message}"); }
        return removed;
    }

    // ──────────────────────── Private Methods ────────────────────────

    sealed record ProviderResult(string Name, DetectedGame[] Games, bool Succeeded);
    sealed record ProviderScan(List<DetectedGame> Games, HashSet<string> FailedProviders);

    static async Task<ProviderScan> RunAllProvidersAsync(CancellationToken ct)
    {
        var tasks = new List<Task<ProviderResult>>();
        int total = _providers.Count;
        int completed = 0;

        ReportProgress(5, "Scanning installed games...");

        foreach (var provider in _providers)
        {
            var p = provider; // capture
            tasks.Add(Task.Run(async () =>
            {
                try
                {
                    using var cts = CancellationTokenSource.CreateLinkedTokenSource(ct);
                    cts.CancelAfter(TimeSpan.FromSeconds(10));

                    var sw = System.Diagnostics.Stopwatch.StartNew();
                    var result = await p.DiscoverAsync(cts.Token);
                    sw.Stop();

                    var list = result?.ToArray() ?? Array.Empty<DetectedGame>();
                    Log($"  [{p.Name}] found {list.Length} games in {sw.ElapsedMilliseconds}ms");

                    int c = Interlocked.Increment(ref completed);
                    int pct = 5 + (int)((c / (double)total) * 85);
                    ReportProgress(pct, $"Scanning {p.Name}...");

                    return new ProviderResult(p.Name, list, true);
                }
                catch (OperationCanceledException)
                {
                    if (ct.IsCancellationRequested)
                        throw;
                    Log($"  [{p.Name}] timed out after 10s");
                    int c = Interlocked.Increment(ref completed);
                    int pct = 5 + (int)((c / (double)total) * 85);
                    ReportProgress(pct, $"Scanning {p.Name}...");
                    return new ProviderResult(p.Name, Array.Empty<DetectedGame>(), false);
                }
                catch (Exception ex)
                {
                    Log($"  [{p.Name}] error: {ex.Message}");
                    int c = Interlocked.Increment(ref completed);
                    int pct = 5 + (int)((c / (double)total) * 85);
                    ReportProgress(pct, $"Scanning {p.Name}...");
                    return new ProviderResult(p.Name, Array.Empty<DetectedGame>(), false);
                }
            }, ct));
        }

        var providerResults = await Task.WhenAll(tasks);

        ReportProgress(92, "Organizing library...");

        // Merge & dedup
        var merged = MergeAndDedup(providerResults.Select(result => result.Games).ToArray());

        // Steam's sandbox demo (AppID 480 "Spacewar") is not a game — never keep it.
        int beforePlaceholder = merged.Count;
        merged.RemoveAll(g => GameIdentityGate.IsPlaceholderTitle(g.Name, g.SteamAppId));
        if (merged.Count != beforePlaceholder)
            Log($"Placeholder filter removed {beforePlaceholder - merged.Count} Spacewar/AppID-480 entr(ies).");

        // Remove hidden games
        var hidden = new HashSet<string>(LoadHiddenIds(), StringComparer.OrdinalIgnoreCase);
        merged.RemoveAll(g => hidden.Contains(g.UniqueId));

        // Identity gate: drop cached "not a game" verdicts (Steam AND IGDB answered unknown).
        // Manual entries and everything without a verdict stay — this check never touches the network.
        int beforeGate = merged.Count;
        merged.RemoveAll(g =>
            !string.IsNullOrWhiteSpace(g.UniqueId) &&
            !g.UniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase) &&
            MediaFailureCache.IsBlocked(g.UniqueId, GameIdentityGate.GateSource, out _));
        if (merged.Count != beforeGate)
            Log($"Identity gate removed {beforeGate - merged.Count} title(s) unknown to both Steam and IGDB.");

        ReportProgress(100, "Ready!");

        return new ProviderScan(
            merged,
            providerResults
                .Where(result => !result.Succeeded)
                .Select(result => result.Name)
                .ToHashSet(StringComparer.OrdinalIgnoreCase));
    }

    private static void StartMetadataResolution(List<DetectedGame> games, long scanId)
    {
        if (games.Count == 0) return;
        var cts = new CancellationTokenSource();
        lock (_lock)
        {
            if (scanId != Interlocked.Read(ref _latestScanRequestId))
            {
                cts.Dispose();
                return;
            }
            try { _currentResolveCts?.Cancel(); } catch { }
            _currentResolveCts = cts;
        }
        cts.CancelAfter(TimeSpan.FromSeconds(30));
        _ = Task.Run(() => ResolveMetadataInBackgroundAsync(games.ToArray(), scanId, cts));
    }

    private static async Task ResolveMetadataInBackgroundAsync(
        DetectedGame[] games, long scanId, CancellationTokenSource cts)
    {
        var semaphore = new SemaphoreSlim(4, 4);
        try
        {
            var tasks = games.Select(async game =>
            {
                bool acquired = false;
                try
                {
                    await semaphore.WaitAsync(cts.Token);
                    acquired = true;
                    using var itemCts = CancellationTokenSource.CreateLinkedTokenSource(cts.Token);
                    itemCts.CancelAfter(TimeSpan.FromSeconds(10));
                    var resolution = await SteamIdResolver.ResolveAsync(game, itemCts.Token);
                    string appId = resolution.AppId ?? string.Empty;
                    string name = !string.IsNullOrWhiteSpace(resolution.DisplayName) ? resolution.DisplayName : game.Name;
                    if (!string.IsNullOrEmpty(appId)) SteamMediaService.RegisterAppId(name, appId);
                    return game with { Name = name, SteamAppId = appId };
                }
                catch (OperationCanceledException) { return game; }
                catch (Exception ex)
                {
                    Log($"Background metadata resolution failed for '{game.Name}' ({ex.GetType().Name}).");
                    return game;
                }
                finally
                {
                    if (acquired) semaphore.Release();
                }
            });

            var resolved = await Task.WhenAll(tasks);
            if (cts.IsCancellationRequested || scanId != Interlocked.Read(ref _latestScanRequestId)) return;

            var resolvedByKey = resolved.ToDictionary(GetGameKey, StringComparer.OrdinalIgnoreCase);
            List<DetectedGame> snapshot;
            lock (_lock)
            {
                if (cts.IsCancellationRequested || scanId != Interlocked.Read(ref _latestScanRequestId)) return;
                var updated = _library.Select(current =>
                    resolvedByKey.TryGetValue(GetGameKey(current), out var replacement)
                        ? current with { Name = replacement.Name, SteamAppId = replacement.SteamAppId }
                        : current).ToArray();
                _library = MergeAndDedup(new[] { updated });
                _library.RemoveAll(game =>
                    GameIdentityGate.IsPlaceholderTitle(game.Name, game.SteamAppId) ||
                    (!string.IsNullOrWhiteSpace(game.UniqueId) &&
                     !game.UniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase) &&
                     MediaFailureCache.IsBlocked(game.UniqueId, GameIdentityGate.GateSource, out _)));
                snapshot = _library.ToList();
            }

            SaveCache();
            Log($"Background metadata resolution completed (scanId={scanId}). {snapshot.Count} games in library.");
            try { LibraryChanged?.Invoke(); }
            catch (Exception ex) { Log($"LibraryChanged event handler error: {ex.Message}"); }
        }
        catch (Exception ex)
        {
            Log($"Background metadata resolution stopped ({ex.GetType().Name}).");
        }
        finally
        {
            semaphore.Dispose();
            lock (_lock)
            {
                if (ReferenceEquals(_currentResolveCts, cts)) _currentResolveCts = null;
            }
            cts.Dispose();
        }
    }

    private static string GetGameKey(DetectedGame game) =>
        !string.IsNullOrWhiteSpace(game.UniqueId)
            ? $"{game.Source}|{game.UniqueId}"
            : $"{game.Source}|{game.LaunchTarget}|{game.InstallDir}|{game.Name}";

    public static List<DetectedGame> MergePreservingFailedProviderGames(
        IEnumerable<DetectedGame> freshGames,
        IEnumerable<DetectedGame> previousGames,
        IEnumerable<string> failedProviders)
    {
        var failed = new HashSet<string>(failedProviders, StringComparer.OrdinalIgnoreCase);
        var retained = previousGames.Where(game => failed.Contains(game.Source ?? ""));
        return MergeAndDedup(new[] { freshGames.Concat(retained).ToArray() });
    }

    static void ReportProgress(int pct, string status)
    {
        try { ScanProgress?.Invoke(pct, status); }
        catch { }
    }

    public static List<DetectedGame> MergeAndDedup(DetectedGame[][] results)
    {
        // Flatten all results, sorted by source priority
        var all = results
            .SelectMany(r => r)
            .Where(g => g != null && !string.IsNullOrWhiteSpace(g.Name))
            .OrderBy(g => SourcePriority.TryGetValue(g.Source ?? "", out var p) ? p : 99)
            .ToList();

        var deduped = new List<DetectedGame>();
        var seenUniqueIds = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var seenExePaths = new Dictionary<string, DetectedGame>(StringComparer.OrdinalIgnoreCase);
        var seenInstallDirs = new Dictionary<string, DetectedGame>(StringComparer.OrdinalIgnoreCase);
        var seenNames = new Dictionary<string, DetectedGame>(StringComparer.OrdinalIgnoreCase);

        foreach (var game in all)
        {
            if (string.IsNullOrWhiteSpace(game.Name))
                continue;

            // 1. Dedup by UniqueId
            if (!string.IsNullOrEmpty(game.UniqueId) && !seenUniqueIds.Add(game.UniqueId))
                continue;

            bool dominated = false;

            // 2. Dedup by exact ExePath
            if (HasUsableExecutablePath(game))
            {
                var normExe = game.ExePath.Trim().ToLowerInvariant();
                if (seenExePaths.TryGetValue(normExe, out var existing))
                {
                    dominated = true;
                }
                else
                {
                    seenExePaths[normExe] = game;
                }
            }

            // 3. Dedup by InstallDir (only for specific installation directories, NOT common or shortcut folders)
            if (!dominated && !string.IsNullOrWhiteSpace(game.InstallDir))
            {
                var normDir = game.InstallDir.TrimEnd('\\', '/').ToLowerInvariant();
                if (!IsCommonFolder(normDir))
                {
                    if (seenInstallDirs.TryGetValue(normDir, out var existing))
                    {
                        if (NameNormalizer.AreSameGame(game.Name, existing.Name) ||
                            game.Source.Equals("Registry", StringComparison.OrdinalIgnoreCase) ||
                            game.Source.Equals("FolderScan", StringComparison.OrdinalIgnoreCase))
                        {
                            dominated = true;
                        }
                    }
                    else
                    {
                        seenInstallDirs[normDir] = game;
                    }
                }
            }

            // 4. Dedup by Normalized Name (fallback matching)
            if (!dominated)
            {
                var normName = NameNormalizer.Normalize(game.Name);
                if (!string.IsNullOrEmpty(normName))
                {
                    if (seenNames.TryGetValue(normName, out var existing))
                    {
                        // Check if both have distinct positive SteamAppIds
                        bool hasDistinctSteamAppId = !string.IsNullOrEmpty(game.SteamAppId) &&
                                                      !string.IsNullOrEmpty(existing.SteamAppId) &&
                                                      game.SteamAppId != existing.SteamAppId &&
                                                      long.TryParse(game.SteamAppId, out long gameId) && gameId > 0 &&
                                                      long.TryParse(existing.SteamAppId, out long existingId) && existingId > 0;

                        // Check if both are distinct official store purchases (e.g. Steam vs Epic vs GOG) with different install paths or launch targets
                        bool distinctOfficialStores = IsOfficialStore(game.Source) &&
                                                      IsOfficialStore(existing.Source) &&
                                                      !game.Source.Equals(existing.Source, StringComparison.OrdinalIgnoreCase) &&
                                                      !string.Equals(game.InstallDir, existing.InstallDir, StringComparison.OrdinalIgnoreCase) &&
                                                      !string.Equals(game.LaunchTarget, existing.LaunchTarget, StringComparison.OrdinalIgnoreCase);

                        if (hasDistinctSteamAppId || distinctOfficialStores)
                        {
                            // Preserve distinct games / legitimate multi-platform purchases
                            dominated = false;
                            Log($"possible duplicate: '{game.Name}' ({game.Source}, {game.UniqueId}) and " +
                                $"'{existing.Name}' ({existing.Source}, {existing.UniqueId}) share the " +
                                "normalized title but are kept as distinct entries (no merge)");
                        }
                        else
                        {
                            dominated = true;
                            Log($"possible duplicate: '{game.Name}' ({game.Source}, {game.UniqueId}) resolved to the " +
                                $"same identity as '{existing.Name}' ({existing.Source}, {existing.UniqueId}); kept '{existing.Name}' only");
                        }
                    }
                    else
                    {
                        seenNames[normName] = game;
                    }
                }
            }

            if (!dominated)
                deduped.Add(game);
        }

        return deduped;
    }

    private static bool HasUsableExecutablePath(DetectedGame game)
    {
        if (string.IsNullOrWhiteSpace(game.ExePath) ||
            !Path.GetExtension(game.ExePath).Equals(".exe", StringComparison.OrdinalIgnoreCase))
            return false;

        // .url shortcuts store IconFile in ExePath for artwork fallback. The icon is not
        // the executable launched by the shortcut and must not drive executable dedup.
        return !(game.Source.Equals("FolderScan", StringComparison.OrdinalIgnoreCase) &&
                 Uri.TryCreate(game.LaunchTarget, UriKind.Absolute, out var targetUri) &&
                 !targetUri.IsFile);
    }

    static bool IsOfficialStore(string source)
    {
        return source != null && (
            source.Equals("Steam", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("Epic", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("GOG", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("Xbox", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("EA", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("Ubisoft", StringComparison.OrdinalIgnoreCase) ||
            source.Equals("Battle.net", StringComparison.OrdinalIgnoreCase));
    }

    static bool IsCommonFolder(string normDir)
    {
        if (string.IsNullOrWhiteSpace(normDir) || normDir.Length <= 3) return true;
        string desktop = Environment.GetFolderPath(Environment.SpecialFolder.Desktop).ToLowerInvariant();
        string commonDesktop = Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory).ToLowerInvariant();
        string docs = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments).ToLowerInvariant();
        string pf = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles).ToLowerInvariant();
        string pfx86 = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86).ToLowerInvariant();
        if (normDir == desktop || normDir == commonDesktop || normDir == docs || normDir == pf || normDir == pfx86) return true;
        if (normDir.EndsWith(@"\games") || normDir.EndsWith(@"\steamlibrary") || normDir.EndsWith(@"\steamapps\common")) return true;
        return false;
    }

    static void LoadCache()
    {
        try
        {
            if (!File.Exists(LibraryCachePath))
                return;

            var json = File.ReadAllText(LibraryCachePath);
            List<DetectedGame> cached = null;
            int schema = LibrarySchemaVersion;

            // v2+ format: { "schema": 2, "games": [...] }. v1 was a bare list (no RawName).
            if (json.TrimStart().StartsWith("{", StringComparison.Ordinal))
            {
                using var doc = JsonDocument.Parse(json);
                var root = doc.RootElement;
                if (root.TryGetProperty("schema", out var schemaProp) && schemaProp.TryGetInt32(out int s))
                    schema = s;
                if (schema == LibrarySchemaVersion &&
                    root.TryGetProperty("games", out var gamesEl) &&
                    gamesEl.ValueKind == JsonValueKind.Array)
                {
                    cached = JsonSerializer.Deserialize<List<DetectedGame>>(gamesEl.GetRawText(), JsonOpts);
                }
            }
            else
            {
                cached = JsonSerializer.Deserialize<List<DetectedGame>>(json, JsonOpts);
            }

            if (schema != LibrarySchemaVersion)
            {
                Log($"Library cache schema is {schema} (expected {LibrarySchemaVersion}); ignoring it for a full rescan.");
                return;
            }

            if (cached != null && cached.Count > 0)
            {
                var hidden = new HashSet<string>(LoadHiddenIds(), StringComparer.OrdinalIgnoreCase);
                cached.RemoveAll(g => hidden.Contains(g.UniqueId));
                // Same gates as a fresh scan: cached "not a game" verdicts and Spacewar
                // placeholders are applied to the cached library immediately at startup.
                cached.RemoveAll(g => GameIdentityGate.IsPlaceholderTitle(g.Name, g.SteamAppId));
                int beforeGate = cached.Count;
                cached.RemoveAll(g =>
                    !string.IsNullOrWhiteSpace(g.UniqueId) &&
                    !g.UniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase) &&
                    MediaFailureCache.IsBlocked(g.UniqueId, GameIdentityGate.GateSource, out _));
                if (cached.Count != beforeGate)
                    Log($"Identity gate removed {beforeGate - cached.Count} cached title(s) unknown to both Steam and IGDB.");
                lock (_lock)
                {
                    _library = cached;
                }
                Log($"Loaded {_library.Count} games from cache (schema {schema}).");
            }
        }
        catch (Exception ex)
        {
            Log($"LoadCache error: {ex.Message}");
        }
    }

    static void SaveCache()
    {
        try
        {
            List<DetectedGame> snapshot;
            lock (_lock)
            {
                snapshot = _library.ToList();
            }
            var payload = new Dictionary<string, object>
            {
                ["schema"] = LibrarySchemaVersion,
                ["generatedAt"] = DateTime.UtcNow.ToString("O"),
                ["games"] = snapshot
            };
            var json = JsonSerializer.Serialize(payload, JsonOpts);
            Directory.CreateDirectory(Path.GetDirectoryName(LibraryCachePath));
            AtomicFile.WriteAllText(LibraryCachePath, json);
        }
        catch (Exception ex)
        {
            Log($"SaveCache error: {ex.Message}");
        }
    }

    static readonly object _hiddenFileLock = new();

    static List<string> LoadHiddenIds()
    {
        lock (_hiddenFileLock)
        {
            try
            {
                if (!File.Exists(HiddenGamesPath))
                    return new List<string>();

                var json = File.ReadAllText(HiddenGamesPath);
                return JsonSerializer.Deserialize<List<string>>(json, JsonOpts) ?? new List<string>();
            }
            catch (Exception ex)
            {
                Log($"LoadHiddenIds error: {ex.Message}");
                return new List<string>();
            }
        }
    }

    static void SaveHiddenIds(List<string> ids)
    {
        lock (_hiddenFileLock)
        {
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(HiddenGamesPath));
                var json = JsonSerializer.Serialize(ids, JsonOpts);
                AtomicFile.WriteAllText(HiddenGamesPath, json);
            }
            catch (Exception ex)
            {
                Log($"SaveHiddenIds error: {ex.Message}");
            }
        }
    }

    static void SetupWatchers()
    {
        try
        {
            // Watch Steam steamapps folders dynamically on all drives
            var steamPath = Providers.SteamProvider.GetSteamPath();
            if (!string.IsNullOrEmpty(steamPath))
            {
                var libs = Providers.SteamProvider.GetLibraryFolders(steamPath);
                foreach (var lib in libs)
                {
                    var steamapps = Path.Combine(lib, "steamapps");
                    if (Directory.Exists(steamapps))
                        AddWatcher(steamapps, "*.acf");
                }
            }

            // Watch Epic manifests
            var epicManifests = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData),
                "Epic", "EpicGamesLauncher", "Data", "Manifests");
            if (Directory.Exists(epicManifests))
            {
                AddWatcher(epicManifests, "*.item");
            }

            // Watch XboxGames folders on all drives
            var xboxDirs = DriveHelper.FindFolderOnAllDrives("XboxGames");
            foreach (var dir in xboxDirs)
            {
                AddWatcher(dir, "*");
            }

            Log($"Setup {_watchers.Count} file watchers.");
        }
        catch (Exception ex)
        {
            Log($"SetupWatchers error: {ex.Message}");
        }
    }

    static void AddWatcher(string directory, string filter)
    {
        string key = null;
        FileSystemWatcher watcher = null;
        try
        {
            if (!Directory.Exists(directory))
                return;

            key = $"{Path.TrimEndingDirectorySeparator(Path.GetFullPath(directory))}|{filter}";
            lock (_watchersLock)
            {
                if (!_watcherKeys.Add(key))
                    return;
            }

            watcher = new FileSystemWatcher(directory)
            {
                Filter = filter,
                NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite | NotifyFilters.CreationTime,
                IncludeSubdirectories = false,
                EnableRaisingEvents = true,
            };

            watcher.Created += OnWatcherEvent;
            watcher.Deleted += OnWatcherEvent;
            watcher.Changed += OnWatcherEvent;
            watcher.Renamed += OnWatcherRenamed;

            lock (_watchersLock)
                _watchers.Add(watcher);
        }
        catch (Exception ex)
        {
            watcher?.Dispose();
            if (key != null)
            {
                lock (_watchersLock)
                    _watcherKeys.Remove(key);
            }
            Log($"AddWatcher error for {directory}: {ex.Message}");
        }
    }

    static void OnWatcherEvent(object sender, FileSystemEventArgs e)
    {
        DebouncedRescan();
    }

    static void OnWatcherRenamed(object sender, RenamedEventArgs e)
    {
        DebouncedRescan();
    }

    static void DebouncedRescan()
    {
        lock (_debounceLock)
        {
            _debounceTimer?.Dispose();
            _debounceTimer = new System.Threading.Timer(_ =>
            {
                Task.Run(async () =>
                {
                    try
                    {
                        Log("Watcher triggered rescan.");
                        await RescanAsync(CancellationToken.None);
                    }
                    catch (Exception ex)
                    {
                        Log($"Debounced rescan error: {ex.Message}");
                    }
                });
            }, null, 3000, Timeout.Infinite);
        }
    }

    public static void Log(string message)
    {
        try
        {
            Directory.CreateDirectory(LogDir);
            var logFile = Path.Combine(LogDir, $"discovery_{DateTime.Now:yyyy-MM-dd}.log");
            var line = $"[{DateTime.Now:HH:mm:ss.fff}] {message}{Environment.NewLine}";
            File.AppendAllText(logFile, line);
        }
        catch
        {
            // Logging should never throw
        }
    }
}
