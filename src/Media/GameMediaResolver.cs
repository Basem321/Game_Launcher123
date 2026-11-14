#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

/// <summary>Resolves installed-game media from verified Steam, IGDB, SteamGridDB, then local art.</summary>
public static class GameMediaResolver
{
    private static readonly HttpClient SteamHttp = new() { Timeout = TimeSpan.FromSeconds(7) };

    private sealed record SteamSearchHit(string AppId, string Name, double Similarity, bool Reduced);
    private sealed record NameMatch(double Similarity, bool Accepted, bool Reduced);

    /// <summary>Raised on a background thread whenever a new "not a game" verdict is recorded
    /// (Steam and IGDB both answered unknown), so hosts can refresh their library.</summary>
    public static event Action? NotAGameVerdictRecorded;

    public static async Task<GameMediaInfo?> ResolveAsync(
        string gameTitle, CancellationToken ct, string? requestedSteamAppId = null, string? localIconPath = null,
        string? uniqueId = null)
    {
        if (string.IsNullOrWhiteSpace(gameTitle)) return null;
        string key = SteamMediaService.CleanGameTitle(gameTitle);
        var candidates = NameCandidateGenerator.Generate(gameTitle, 5);
        string failKey = string.IsNullOrWhiteSpace(uniqueId) ? key : uniqueId.Trim();

        if (IsSystemAction(key))
        {
            return new GameMediaInfo
            {
                Title = gameTitle, Genre = "System", Description = "", Source = "Local",
                CachedAt = DateTime.UtcNow, LookupVersion = SteamMediaService.CurrentLookupVersion
            };
        }

        MediaLookupTrace trace = MediaLookupDiagnostics.Begin(gameTitle, candidates);

        if (SteamMediaService._cache.TryGetValue(key, out var cached) &&
            cached.LookupVersion >= SteamMediaService.CurrentLookupVersion &&
            DateTime.UtcNow - cached.CachedAt < SteamMediaService.CacheTtl &&
            (string.IsNullOrWhiteSpace(requestedSteamAppId) ||
             string.Equals(cached.AppId, requestedSteamAppId, StringComparison.Ordinal)) &&
            !string.IsNullOrWhiteSpace(cached.LocalHeroPath) && System.IO.File.Exists(cached.LocalHeroPath))
        {
            trace.SetSource("Steam", CachedLookupStatus(cached.SteamLookupResult));
            trace.SetSource("Proxy", "cached result; source of that lookup did not change");
            trace.SetSource("IGDB", CachedLookupStatus(cached.IgdbLookupResult));
            trace.SetSource("SteamGridDB", CachedLookupStatus(cached.SteamGridDbLookupResult));
            trace.SetFinal(cached.ImageSource, cached.VideoSource);
            return cached;
        }
        var media = new GameMediaInfo
        {
            Title = candidates.FirstOrDefault()?.Name ?? gameTitle,
            Genre = "Game",
            Description = "",
            CachedAt = DateTime.UtcNow,
            LookupVersion = SteamMediaService.CurrentLookupVersion
        };

        // Manual "Fix match" overrides (overrides.json) win over every automatic source.
        var overrideEntry = uniqueId != null ? SteamIdResolver.TryGetOverride(uniqueId) : null;
        if (overrideEntry != null)
        {
            if (string.IsNullOrWhiteSpace(requestedSteamAppId) && !string.IsNullOrWhiteSpace(overrideEntry.AppId))
                requestedSteamAppId = overrideEntry.AppId;
            trace.SetSource("Override", $"manual override: appId='{overrideEntry.AppId}', " +
                $"igdb='{overrideEntry.IgdbGameId}', sgdb='{overrideEntry.SteamGridDbGameId}'");
        }

        GameMediaInfo? steamMedia = null;
        string? trustedAppId = requestedSteamAppId;
        if (string.IsNullOrWhiteSpace(trustedAppId) && SteamMediaService.AppIdCache.TryGetValue(key, out string? cachedAppId))
            trustedAppId = cachedAppId;

        if (IsBlockedByFailureCache(failKey, "Steam", trace))
        {
            steamMedia = null;
        }
        else if (!string.IsNullOrWhiteSpace(trustedAppId))
        {
            var steamLookup = await ReadSteamAppAsync(gameTitle, trustedAppId, candidates, ct);
            steamMedia = steamLookup.Media;
            trace.SetSource("Steam", steamLookup.Status);
            MediaFailureCache.RecordFromStatus(failKey, "Steam", steamLookup.Status);
        }
        else
        {
            var steamLookup = await SearchSteamAsync(gameTitle, key, candidates, ct);
            steamMedia = steamLookup.Media;
            trace.SetSource("Steam", steamLookup.Status);
            MediaFailureCache.RecordFromStatus(failKey, "Steam", steamLookup.Status);
        }

        ArtworkCandidatesResult? steamArtwork = null;
        if (steamMedia != null)
        {
            CopyMetadata(steamMedia, media, overwrite: true);
            if (!string.IsNullOrWhiteSpace(media.LogoUrl))
            {
                media.LocalLogoPath = await SteamMediaService.DownloadAndCacheImageAsync(
                    media.LogoUrl, $"logo_{media.AppId}.png", ct);
                if (string.IsNullOrWhiteSpace(media.LocalLogoPath)) media.LogoUrl = "";
            }
            steamArtwork = await BackgroundArtworkService.EvaluateAsync(
                steamMedia.BackgroundCandidates, key, ct);
            trace.SetSource("Steam artwork", DescribeArtwork(steamArtwork));
        }

        // Step 2: hosted media proxy (works without local API keys when configured).
        GameMediaInfo? proxyMedia = null;
        if (steamMedia == null || string.IsNullOrWhiteSpace(media.VideoUrl) || string.IsNullOrWhiteSpace(media.Description))
        {
            if (!IsBlockedByFailureCache(failKey, "Proxy", trace))
            {
                proxyMedia = await ProxyMediaService.SearchCandidatesAsync(gameTitle, candidates, ct, trace);
                if (proxyMedia != null)
                {
                    FillMissingPieces(proxyMedia, media, steamMedia != null);
                    if (string.IsNullOrWhiteSpace(media.VideoUrl) && !string.IsNullOrWhiteSpace(proxyMedia.VideoUrl))
                    {
                        media.VideoUrl = proxyMedia.VideoUrl;
                        media.VideoType = proxyMedia.VideoType;
                        media.VideoIds = proxyMedia.VideoIds;
                        media.VideoSource = proxyMedia.VideoSource;
                    }
                    if (steamArtwork == null && proxyMedia.BackgroundCandidates.Count > 0)
                    {
                        var evaluated = await BackgroundArtworkService.EvaluateAsync(proxyMedia.BackgroundCandidates, key, ct);
                        steamArtwork = evaluated;
                        trace.SetSource("Proxy artwork", DescribeArtwork(evaluated));
                    }
                }
                else
                {
                    MediaFailureCache.RecordFromStatus(failKey, "Proxy", trace.GetSource("Proxy"));
                }
            }
        }
        else
        {
            trace.SetSource("Proxy", "not queried: Steam supplied image, video and description");
        }

        ArtworkSelection? selectedArtwork = steamArtwork?.Preferred;
        ArtworkSelection? igdbFallback = null;
        GameMediaInfo? igdbMedia = null;
        string igdbOverrideId = overrideEntry?.IgdbGameId ?? "";
        bool needsIgdb = selectedArtwork == null || string.IsNullOrWhiteSpace(media.VideoUrl) ||
                         (string.IsNullOrWhiteSpace(media.Description) && string.IsNullOrWhiteSpace(media.AppId));
        if (!string.IsNullOrWhiteSpace(igdbOverrideId))
        {
            if (!IsBlockedByFailureCache(failKey, "IGDB", trace))
            {
                igdbMedia = await IgdbMediaService.SearchByIdAsync(igdbOverrideId, gameTitle, ct, trace);
                MediaFailureCache.RecordFromStatus(failKey, "IGDB", trace.GetSource("IGDB"));
            }
        }
        else if (needsIgdb)
        {
            if (!IsBlockedByFailureCache(failKey, "IGDB", trace))
            {
                igdbMedia = await IgdbMediaService.SearchCandidatesAsync(gameTitle, candidates, ct, trace);
                MediaFailureCache.RecordFromStatus(failKey, "IGDB", trace.GetSource("IGDB"));
            }
        }
        else
        {
            trace.SetSource("IGDB", "not queried: Steam already supplied a qualifying image and video");
        }
        if (igdbMedia != null)
        {
            CopyMetadata(igdbMedia, media, overwrite: steamMedia == null);
            if (string.IsNullOrWhiteSpace(media.VideoUrl) && !string.IsNullOrWhiteSpace(igdbMedia.VideoUrl))
            {
                media.VideoUrl = igdbMedia.VideoUrl;
                media.VideoType = igdbMedia.VideoType;
                media.VideoIds = igdbMedia.VideoIds;
                media.VideoSource = "IGDB";
            }
            if (selectedArtwork == null && igdbMedia.BackgroundCandidates.Count > 0)
            {
                var evaluated = await BackgroundArtworkService.EvaluateAsync(igdbMedia.BackgroundCandidates, key, ct);
                selectedArtwork = evaluated.Preferred;
                igdbFallback = evaluated.Fallback;
                trace.SetSource("IGDB artwork", DescribeArtwork(evaluated));
            }
        }

        // Identity gate: Steam and IGDB are the two authorities that decide whether an
        // installed title is a game. When both definitively answered "unknown" (no manual
        // override, not a manual entry), record a long-lived "not a game" verdict so the
        // discovery pipeline drops it from the library on the next scan.
        bool isManualEntry = uniqueId != null &&
                             uniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase);
        bool steamUnknown = steamMedia == null &&
                            MediaFailureCache.GetKind(failKey, "Steam") == MediaFailureKind.NotFound;
        bool igdbUnknown = igdbMedia == null &&
                           MediaFailureCache.GetKind(failKey, "IGDB") == MediaFailureKind.NotFound;
        if (!string.IsNullOrWhiteSpace(uniqueId) &&
            candidates.Count > 0 &&
            GameIdentityGate.ShouldDropAsNotAGame(isManualEntry, overrideEntry != null, steamUnknown, igdbUnknown))
        {
            MediaFailureCache.Record(failKey, GameIdentityGate.GateSource, MediaFailureKind.NotAGame);
            trace.SetSource("Identity",
                $"Steam and IGDB both answered 'unknown' -> marked not a game for " +
                $"{MediaFailureCache.TtlFor(MediaFailureKind.NotAGame).TotalDays:0} days");
            try { NotAGameVerdictRecorded?.Invoke(); } catch { }
        }

        GameMediaInfo? steamGridMedia = null;
        ArtworkSelection? steamGridFallback = null;
        string sgdbOverrideId = overrideEntry?.SteamGridDbGameId ?? "";
        if (!string.IsNullOrWhiteSpace(sgdbOverrideId))
        {
            if (!IsBlockedByFailureCache(failKey, "SteamGridDB", trace))
            {
                steamGridMedia = await SteamGridDbService.SearchByIdAsync(sgdbOverrideId, gameTitle, ct, trace);
                MediaFailureCache.RecordFromStatus(failKey, "SteamGridDB", trace.GetSource("SteamGridDB"));
            }
        }
        else if (selectedArtwork == null || string.IsNullOrWhiteSpace(media.LogoUrl))
        {
            if (!IsBlockedByFailureCache(failKey, "SteamGridDB", trace))
            {
                steamGridMedia = await SteamGridDbService.SearchAsync(gameTitle, candidates, ct, trace);
                MediaFailureCache.RecordFromStatus(failKey, "SteamGridDB", trace.GetSource("SteamGridDB"));
            }
        }
        else
        {
            trace.SetSource("SteamGridDB", "not queried: preferred image and logo already available");
        }
        if (steamGridMedia != null)
        {
            if (string.IsNullOrWhiteSpace(media.LogoUrl)) media.LogoUrl = steamGridMedia.LogoUrl;
            if (string.IsNullOrWhiteSpace(media.CoverUrl)) media.CoverUrl = steamGridMedia.CoverUrl;
            if (selectedArtwork == null && steamGridMedia.BackgroundCandidates.Count > 0)
            {
                var evaluated = await BackgroundArtworkService.EvaluateAsync(steamGridMedia.BackgroundCandidates, key, ct);
                selectedArtwork = evaluated.Preferred;
                steamGridFallback = evaluated.Fallback;
                trace.SetSource("SteamGridDB artwork", DescribeArtwork(evaluated));
            }
        }

        // Step 5: keyless Wikipedia — cover and description only, never video or logo.
        GameMediaInfo? wikiMedia = null;
        ArtworkSelection? wikiFallback = null;
        if (string.IsNullOrWhiteSpace(media.Description) || string.IsNullOrWhiteSpace(media.CoverUrl))
        {
            if (!IsBlockedByFailureCache(failKey, "Wikipedia", trace))
            {
                wikiMedia = await WikipediaMediaService.SearchCandidatesAsync(gameTitle, candidates, ct, trace);
                if (wikiMedia != null)
                {
                    if (string.IsNullOrWhiteSpace(media.Description)) media.Description = wikiMedia.Description;
                    if (string.IsNullOrWhiteSpace(media.CoverUrl) && !string.IsNullOrWhiteSpace(wikiMedia.CoverUrl))
                        media.CoverUrl = wikiMedia.CoverUrl;
                    if (string.IsNullOrWhiteSpace(media.Title) || media.Title == candidates.FirstOrDefault()?.Name)
                        media.Title = wikiMedia.Title;
                    if (selectedArtwork == null && wikiMedia.BackgroundCandidates.Count > 0)
                    {
                        var evaluated = await BackgroundArtworkService.EvaluateAsync(wikiMedia.BackgroundCandidates, key, ct);
                        selectedArtwork = evaluated.Preferred;
                        wikiFallback = evaluated.Fallback;
                        trace.SetSource("Wikipedia artwork", DescribeArtwork(evaluated));
                    }
                }
                else
                {
                    MediaFailureCache.RecordFromStatus(failKey, "Wikipedia", trace.GetSource("Wikipedia"));
                }
            }
        }
        else
        {
            trace.SetSource("Wikipedia", "not queried: cover and description already available");
        }

        selectedArtwork ??= steamArtwork?.Fallback ?? igdbFallback ?? steamGridFallback ?? wikiFallback;

        if (selectedArtwork == null && steamArtwork?.Panoramic != null)
            selectedArtwork = steamArtwork.Panoramic;

        if (selectedArtwork == null)
        {
            string localPath = BackgroundArtworkService.CreateLocalFallback(
                gameTitle, localIconPath, key + "|" + (localIconPath ?? ""), out string dominantColor);
            media.Source = "Local";
            media.HeroUrl = new Uri(localPath).AbsoluteUri;
            media.PosterUrl = media.HeroUrl;
            media.LocalHeroPath = localPath;
            media.ImageSource = "Local icon/title fallback";
            media.DominantColor = dominantColor;
            media.IsPanoramicBackground = false;
            trace.SetSource("Local fallback", "generated 1920x1080 artwork from the installed icon and title");
        }
        else
        {
            media.HeroUrl = selectedArtwork.LocalPath;
            media.PosterUrl = new Uri(selectedArtwork.LocalPath).AbsoluteUri;
            media.LocalHeroPath = selectedArtwork.LocalPath;
            media.ImageSource = selectedArtwork.Source;
            media.DominantColor = selectedArtwork.DominantColor;
            media.IsPanoramicBackground = selectedArtwork.Panoramic;
            if (steamMedia == null && igdbMedia == null && steamGridMedia != null)
                media.Source = "SteamGridDB";
            trace.SetSource("Selected artwork", $"{selectedArtwork.Source}, {selectedArtwork.Width}x{selectedArtwork.Height}");
        }

        if (string.IsNullOrWhiteSpace(media.LogoUrl))
            media.Title = candidates.FirstOrDefault(c => !c.Reduced)?.Name ?? gameTitle;
        if (string.IsNullOrWhiteSpace(media.VideoUrl)) media.VideoSource = "";
        media.CachedAt = DateTime.UtcNow;
        media.LookupVersion = SteamMediaService.CurrentLookupVersion;
        media.SteamLookupResult = trace.GetSource("Steam");
        media.IgdbLookupResult = trace.GetSource("IGDB");
        media.SteamGridDbLookupResult = trace.GetSource("SteamGridDB");
        trace.SetFinal(media.ImageSource, media.VideoSource);
        SteamMediaService._cache[key] = media;
        if (!string.IsNullOrWhiteSpace(media.AppId))
            SteamMediaService._cache[$"appid:{media.AppId}"] = media;
        SteamMediaService.SaveDiskCache();
        return media;
    }

    private static async Task<(GameMediaInfo? Media, string Status)> SearchSteamAsync(
        string originalName, string cacheKey, IReadOnlyList<NameCandidate> candidates, CancellationToken ct)
    {
        var hits = new List<SteamSearchHit>();
        int queried = 0;
        bool anyNetworkError = false;
        foreach (var candidate in candidates.Take(5))
        {
            ct.ThrowIfCancellationRequested();
            queried++;
            string url = "https://store.steampowered.com/api/storesearch/?term=" +
                         Uri.EscapeDataString(candidate.Name) + "&l=english&cc=us";
            try
            {
                using var response = await SteamHttp.GetAsync(url, ct);
                if (!response.IsSuccessStatusCode) continue;
                using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
                if (!document.RootElement.TryGetProperty("items", out var items) || items.ValueKind != JsonValueKind.Array)
                    continue;
                foreach (var item in items.EnumerateArray())
                {
                    string name = item.TryGetProperty("name", out var nameProperty) ? nameProperty.GetString() ?? "" : "";
                    string id = item.TryGetProperty("id", out var idProperty) ? idProperty.ToString() : "";
                    if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                    double similarity = NameCleaner.LevenshteinSimilarity(candidate.Name, name);
                    if (similarity >= (candidate.Reduced ? 0.95 : 0.80))
                        hits.Add(new SteamSearchHit(id, name, similarity, candidate.Reduced));
                }
            }
            catch (OperationCanceledException) { throw; }
            catch (Exception ex)
            {
                // A transport failure must never read as "Steam says unknown" — the
                // identity gate relies on that distinction to avoid false condemnations.
                if (ex is HttpRequestException || ex is TaskCanceledException) anyNetworkError = true;
            }
        }

        var alternatives = hits.GroupBy(h => h.AppId).Select(g => g.OrderByDescending(h => h.Similarity).First())
            .OrderByDescending(h => h.Similarity).Take(5).ToArray();
        if (alternatives.Length == 0)
        {
            if (queried == 0) return (null, "skipped: no search candidates");
            if (anyNetworkError)
                return (null, $"network: store unreachable across {queried} name candidate request(s)");
            return (null, $"no verified store result after {queried} name candidates");
        }

        string reasons = "";
        var verified = new List<(GameMediaInfo Media, SteamSearchHit Hit)>();
        foreach (var hit in alternatives.Take(2))
        {
            var (media, status) = await ReadSteamAppAsync(originalName, hit.AppId, candidates, ct);
            if (media != null)
            {
                verified.Add((media, hit));
            }
            reasons += (reasons.Length == 0 ? "" : "; ") + status;
        }
        if (verified.Count == 0)
            return (null, $"search results failed appdetails game/title validation: {reasons}");

        var winner = verified.OrderByDescending(entry => entry.Media.AlternativeSteamMatches.FirstOrDefault()?.Similarity ?? 0).First();
        winner.Media.AlternativeSteamMatches = verified.Select(entry => new SteamMediaAlternative
        {
            AppId = entry.Media.AppId,
            Name = entry.Media.Title,
            Similarity = entry.Media.AlternativeSteamMatches.FirstOrDefault()?.Similarity ?? 0
        }).ToList();
        SteamMediaService.AppIdCache[cacheKey] = winner.Media.AppId;
        return (winner.Media, $"verified {winner.Media.Title} ({winner.Media.AlternativeSteamMatches[0].Similarity:P0}); {verified.Count - 1} verified alternate match(es) saved; {queried} candidate searches");
    }

    private static async Task<(GameMediaInfo? Media, string Status)> ReadSteamAppAsync(
        string originalName, string appId, IReadOnlyList<NameCandidate> candidates, CancellationToken ct)
    {
        if (!long.TryParse(appId, out _)) return (null, "invalid AppID");
        try
        {
            string url = $"https://store.steampowered.com/api/appdetails?appids={Uri.EscapeDataString(appId)}&l=english";
            using var response = await SteamHttp.GetAsync(url, ct);
            if (!response.IsSuccessStatusCode) return (null, $"appdetails HTTP {(int)response.StatusCode}");
            using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            if (!document.RootElement.TryGetProperty(appId, out var app) ||
                !app.TryGetProperty("success", out var success) || success.ValueKind != JsonValueKind.True ||
                !app.TryGetProperty("data", out var data))
                return (null, "appdetails has no game data");

            string type = data.TryGetProperty("type", out var typeProperty) ? typeProperty.GetString() ?? "" : "";
            if (!type.Equals("game", StringComparison.OrdinalIgnoreCase))
                return (null, $"rejected appdetails type '{type}' (expected game)");

            string title = data.TryGetProperty("name", out var titleProperty) ? titleProperty.GetString() ?? "" : "";
            NameMatch match = FindNameMatch(title, candidates);
            if (!match.Accepted)
                return (null, $"rejected title {title} (similarity {match.Similarity:P0})");

            var media = new GameMediaInfo
            {
                Title = title,
                AppId = appId,
                Source = "Steam",
                Genre = ReadSteamGenres(data),
                Description = data.TryGetProperty("short_description", out var description)
                    ? System.Net.WebUtility.HtmlDecode(description.GetString() ?? "") : "",
                CachedAt = DateTime.UtcNow,
                LookupVersion = SteamMediaService.CurrentLookupVersion,
                LogoUrl = $"https://cdn.akamai.steamstatic.com/steam/apps/{appId}/logo.png",
                CoverUrl = $"https://cdn.akamai.steamstatic.com/steam/apps/{appId}/library_600x900.jpg",
                PosterUrl = data.TryGetProperty("header_image", out var header) ? header.GetString() ?? "" : ""
            };

            AddSteamBackground(data, "background_raw", "Steam background_raw", media.BackgroundCandidates);
            AddSteamBackground(data, "page_bg_raw", "Steam page_bg_raw", media.BackgroundCandidates);
            if (data.TryGetProperty("screenshots", out var screenshots) && screenshots.ValueKind == JsonValueKind.Array)
            {
                foreach (var screenshot in screenshots.EnumerateArray().Take(8))
                {
                    AddSteamBackground(screenshot, "path_full", "Steam screenshot", media.BackgroundCandidates);
                }
            }
            media.BackgroundCandidates.Add(new GameMediaImageCandidate
            {
                Url = $"https://cdn.akamai.steamstatic.com/steam/apps/{appId}/library_hero.jpg",
                Source = "Steam library_hero",
                IsPanoramicFallback = true
            });

            if (data.TryGetProperty("movies", out var movies) && movies.ValueKind == JsonValueKind.Array && movies.GetArrayLength() > 0)
            {
                JsonElement movie = movies[0];
                if (movie.TryGetProperty("hls_h264", out var hls) && !string.IsNullOrWhiteSpace(hls.GetString()))
                {
                    media.VideoUrl = hls.GetString() ?? "";
                    media.VideoType = "hls";
                }
                else if (movie.TryGetProperty("mp4", out var mp4) && mp4.ValueKind == JsonValueKind.Object)
                {
                    if (mp4.TryGetProperty("max", out var max) && !string.IsNullOrWhiteSpace(max.GetString()))
                        media.VideoUrl = max.GetString() ?? "";
                    else if (mp4.TryGetProperty("480", out var low) && !string.IsNullOrWhiteSpace(low.GetString()))
                        media.VideoUrl = low.GetString() ?? "";
                    if (!string.IsNullOrWhiteSpace(media.VideoUrl)) media.VideoType = "mp4";
                }
                if (movie.TryGetProperty("thumbnail", out var thumbnail) && !string.IsNullOrWhiteSpace(thumbnail.GetString()))
                    media.PosterUrl = thumbnail.GetString() ?? media.PosterUrl;
                if (!string.IsNullOrWhiteSpace(media.VideoUrl)) media.VideoSource = "Steam";
            }

            media.AlternativeSteamMatches.Add(new SteamMediaAlternative
            {
                AppId = appId, Name = title, Similarity = match.Similarity
            });
            return (media, $"verified game {title} ({match.Similarity:P0})");
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex) { return (null, $"appdetails request failed: {ex.GetType().Name}"); }
    }

    private static NameMatch FindNameMatch(string title, IReadOnlyList<NameCandidate> candidates)
    {
        double highest = 0;
        bool accepted = false;
        bool reduced = false;
        foreach (var candidate in candidates)
        {
            double similarity = NameCleaner.LevenshteinSimilarity(candidate.Name, title);
            double threshold = candidate.Reduced ? 0.95 : 0.80;
            bool matches = similarity >= threshold;
            if (similarity > highest)
            {
                highest = similarity;
                reduced = candidate.Reduced;
            }
            accepted |= matches;
        }
        return new NameMatch(highest, accepted, reduced);
    }

    private static string ReadSteamGenres(JsonElement data)
    {
        if (!data.TryGetProperty("genres", out var genres) || genres.ValueKind != JsonValueKind.Array) return "Game";
        var values = new List<string>();
        foreach (var genre in genres.EnumerateArray())
            if (genre.TryGetProperty("description", out var description) && !string.IsNullOrWhiteSpace(description.GetString()))
                values.Add(description.GetString()!);
        return values.Count > 0 ? string.Join(" / ", values) : "Game";
    }

    private static void AddSteamBackground(JsonElement element, string propertyName, string source,
        List<GameMediaImageCandidate> candidates)
    {
        if (!element.TryGetProperty(propertyName, out var property)) return;
        string url = property.GetString() ?? "";
        if (string.IsNullOrWhiteSpace(url)) return;
        candidates.Add(new GameMediaImageCandidate { Url = url, Source = source });
    }

    private static void CopyMetadata(GameMediaInfo from, GameMediaInfo to, bool overwrite)
    {
        if (overwrite || string.IsNullOrWhiteSpace(to.Title)) to.Title = from.Title;
        if (overwrite || string.IsNullOrWhiteSpace(to.AppId)) to.AppId = from.AppId;
        if (overwrite || string.IsNullOrWhiteSpace(to.Genre) || to.Genre == "Game") to.Genre = from.Genre;
        if (overwrite || string.IsNullOrWhiteSpace(to.Description)) to.Description = from.Description;
        if (overwrite || string.IsNullOrWhiteSpace(to.LogoUrl)) to.LogoUrl = from.LogoUrl;
        if (overwrite || string.IsNullOrWhiteSpace(to.CoverUrl)) to.CoverUrl = from.CoverUrl;
        if (overwrite || string.IsNullOrWhiteSpace(to.VideoUrl))
        {
            to.VideoUrl = from.VideoUrl;
            to.VideoType = from.VideoType;
            to.VideoSource = from.VideoSource;
        }
        if (overwrite || string.IsNullOrWhiteSpace(to.PosterUrl)) to.PosterUrl = from.PosterUrl;
        if (overwrite || string.IsNullOrWhiteSpace(to.Source)) to.Source = from.Source;
    }

    private static string DescribeArtwork(ArtworkCandidatesResult? result)
    {
        if (result == null) return "not available";
        if (result.Preferred != null)
            return $"preferred {result.Preferred.Source} {result.Preferred.Width}x{result.Preferred.Height}";
        if (result.Fallback != null)
            return $"quality fallback {result.Fallback.Source} {result.Fallback.Width}x{result.Fallback.Height}; " +
                   string.Join(", ", result.Rejections.Take(3));
        if (result.Panoramic != null)
            return $"panoramic fallback {result.Panoramic.Source} {result.Panoramic.Width}x{result.Panoramic.Height}";
        return result.Rejections.Count == 0 ? "no background returned" : string.Join(", ", result.Rejections.Take(4));
    }

    private static string CachedLookupStatus(string? result) =>
        string.IsNullOrWhiteSpace(result) ? "cached result; provider diagnostics were not recorded" : result;

    private static bool IsBlockedByFailureCache(string failKey, string source, MediaLookupTrace trace)
    {
        if (!MediaFailureCache.IsBlocked(failKey, source, out string reason)) return false;
        trace.SetSource(source, "skipped: " + reason);
        return true;
    }

    /// <summary>Fills only the gaps the proxy found without stomping on better data:
    /// Steam data (already present) keeps priority; everything else fills empty fields.</summary>
    private static void FillMissingPieces(GameMediaInfo from, GameMediaInfo to, bool steamSupplied)
    {
        if (steamSupplied)
        {
            if (string.IsNullOrWhiteSpace(to.Description)) to.Description = from.Description;
            if (string.IsNullOrWhiteSpace(to.Genre) || to.Genre == "Game") to.Genre = from.Genre;
            if (string.IsNullOrWhiteSpace(to.CoverUrl)) to.CoverUrl = from.CoverUrl;
        }
        else
        {
            CopyMetadata(from, to, overwrite: true);
        }
    }

    private static bool IsSystemAction(string title) =>
        title.Equals("Open Location", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Open", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Back", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Games", StringComparison.OrdinalIgnoreCase);
}
