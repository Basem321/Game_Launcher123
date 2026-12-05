#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Naming;
using RadialLauncher.Discovery;
using RadialLauncher.Infrastructure.Graphics;
using RadialLauncher.Media.Sources;

namespace RadialLauncher.Media;

/// <summary>Coordinates game media resolution across ordered IMediaSource providers.</summary>
public class MediaResolver
{
    public static MediaResolver Default => RadialLauncher.App.CompositionRoot.Current.MediaResolver;

    private readonly IReadOnlyList<IMediaSource> _sources;
    private readonly IMediaSource? _steamSource;
    private readonly IMediaSource? _proxySource;
    private readonly IMediaSource? _igdbSource;
    private readonly IMediaSource? _steamGridDbSource;
    private readonly IMediaSource? _wikiSource;
    private readonly IMediaSource? _localSource;

    public static event Action? NotAGameVerdictRecorded;

    public MediaResolver(IEnumerable<IMediaSource>? sources = null)
    {
        if (sources != null)
        {
            _sources = sources.ToList();
            _steamSource = _sources.FirstOrDefault(s => s.Name.Equals("Steam", StringComparison.OrdinalIgnoreCase));
            _proxySource = _sources.FirstOrDefault(s => s.Name.Equals("Proxy", StringComparison.OrdinalIgnoreCase));
            _igdbSource = _sources.FirstOrDefault(s => s.Name.Equals("IGDB", StringComparison.OrdinalIgnoreCase));
            _steamGridDbSource = _sources.FirstOrDefault(s => s.Name.Equals("SteamGridDB", StringComparison.OrdinalIgnoreCase));
            _wikiSource = _sources.FirstOrDefault(s => s.Name.Equals("Wikipedia", StringComparison.OrdinalIgnoreCase));
            _localSource = _sources.FirstOrDefault(s => s.Name.Equals("Local", StringComparison.OrdinalIgnoreCase)) ?? new LocalFallbackSource();
        }
        else
        {
            var s = new SteamMediaSource();
            var p = new ProxyMediaSource();
            var i = new IgdbMediaSource(RadialLauncher.App.CompositionRoot.Current.IgdbMediaService);
            var sg = new SteamGridDbSource();
            var w = new WikipediaMediaSource();
            var l = new LocalFallbackSource();
            _steamSource = s;
            _proxySource = p;
            _igdbSource = i;
            _steamGridDbSource = sg;
            _wikiSource = w;
            _localSource = l;
            _sources = new IMediaSource[] { s, p, i, sg, w, l };
        }
    }

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        string gameTitle = query.Title;
        if (string.IsNullOrWhiteSpace(gameTitle)) return null;
        string key = SteamMediaService.CleanGameTitle(gameTitle);
        var candidates = query.Candidates.Count > 0 ? query.Candidates : NameCandidateGenerator.Generate(gameTitle, 5);
        query.Candidates = candidates;
        string failKey = string.IsNullOrWhiteSpace(query.UniqueId) ? key : query.UniqueId.Trim();

        if (IsSystemAction(key))
        {
            return new GameMediaInfo
            {
                Title = gameTitle, Genre = "System", Description = "", Source = "Local",
                CachedAt = DateTime.UtcNow, LookupVersion = SteamMediaService.CurrentLookupVersion
            };
        }

        MediaLookupTrace trace = MediaLookupDiagnostics.Begin(gameTitle, candidates);
        query.Trace = trace;

        if (SteamMediaService._cache.TryGetValue(key, out var cached) &&
            cached.LookupVersion >= SteamMediaService.CurrentLookupVersion &&
            DateTime.UtcNow - cached.CachedAt < SteamMediaService.CacheTtl &&
            (string.IsNullOrWhiteSpace(query.SteamAppId) ||
             string.Equals(cached.AppId, query.SteamAppId, StringComparison.Ordinal)) &&
            !string.IsNullOrWhiteSpace(cached.LocalHeroPath) && File.Exists(cached.LocalHeroPath))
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

        var overrideEntry = query.Override ?? (query.UniqueId != null ? SteamIdResolver.TryGetOverride(query.UniqueId) : null);
        if (overrideEntry != null)
        {
            query.Override = overrideEntry;
            if (string.IsNullOrWhiteSpace(query.SteamAppId) && !string.IsNullOrWhiteSpace(overrideEntry.AppId))
                query.SteamAppId = overrideEntry.AppId;
            trace.SetSource("Override", $"manual override: appId='{overrideEntry.AppId}', " +
                $"igdb='{overrideEntry.IgdbGameId}', sgdb='{overrideEntry.SteamGridDbGameId}'");
        }

        MediaResult? steamMedia = null;
        if (_steamSource != null && (overrideEntry != null || !IsBlockedByFailureCache(failKey, "Steam", trace)))
        {
            try
            {
                if (_steamSource is SteamMediaSource sms)
                {
                    var (sMedia, sStatus) = await sms.ResolveWithStatusAsync(query, ct);
                    steamMedia = sMedia;
                    trace.SetSource("Steam", sStatus);
                    MediaFailureCache.RecordFromStatus(failKey, "Steam", sStatus);
                }
                else
                {
                    steamMedia = await _steamSource.ResolveAsync(query, ct);
                    string status = steamMedia != null ? $"verified {steamMedia.Title}" : "no match";
                    trace.SetSource("Steam", status);
                }
            }
            catch (Exception ex)
            {
                trace.SetSource("Steam", $"error: {ex.Message}");
            }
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

        // Step 2: hosted media proxy
        MediaResult? proxyMedia = null;
        if (_proxySource != null && (steamMedia == null || string.IsNullOrWhiteSpace(media.VideoUrl) || string.IsNullOrWhiteSpace(media.Description)))
        {
            if (!IsBlockedByFailureCache(failKey, "Proxy", trace))
            {
                try
                {
                    proxyMedia = await _proxySource.ResolveAsync(query, ct);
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
                catch (Exception ex)
                {
                    trace.SetSource("Proxy", $"error: {ex.Message}");
                }
            }
        }
        else
        {
            trace.SetSource("Proxy", "not queried: Steam supplied image, video and description");
        }

        ArtworkSelection? selectedArtwork = steamArtwork?.Preferred;
        ArtworkSelection? igdbFallback = null;
        MediaResult? igdbMedia = null;
        string igdbOverrideId = overrideEntry?.IgdbGameId ?? "";
        bool needsIgdb = selectedArtwork == null || string.IsNullOrWhiteSpace(media.VideoUrl) ||
                         (string.IsNullOrWhiteSpace(media.Description) && string.IsNullOrWhiteSpace(media.AppId));
        if (_igdbSource != null && (!string.IsNullOrWhiteSpace(igdbOverrideId) || (needsIgdb && !IsBlockedByFailureCache(failKey, "IGDB", trace))))
        {
            try
            {
                igdbMedia = await _igdbSource.ResolveAsync(query, ct);
                MediaFailureCache.RecordFromStatus(failKey, "IGDB", trace.GetSource("IGDB"));
            }
            catch (Exception ex)
            {
                trace.SetSource("IGDB", $"error: {ex.Message}");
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

        // Identity gate
        bool isManualEntry = query.UniqueId != null &&
                             query.UniqueId.StartsWith("Manual_", StringComparison.OrdinalIgnoreCase);
        bool steamUnknown = steamMedia == null &&
                            MediaFailureCache.GetKind(failKey, "Steam") == MediaFailureKind.NotFound;
        bool igdbUnknown = igdbMedia == null &&
                           MediaFailureCache.GetKind(failKey, "IGDB") == MediaFailureKind.NotFound;
        if (!string.IsNullOrWhiteSpace(query.UniqueId) &&
            candidates.Count > 0 &&
            GameIdentityGate.ShouldDropAsNotAGame(isManualEntry, overrideEntry != null, steamUnknown, igdbUnknown))
        {
            MediaFailureCache.Record(failKey, GameIdentityGate.GateSource, MediaFailureKind.NotAGame);
            trace.SetSource("Identity",
                $"Steam and IGDB both answered 'unknown' -> marked not a game for " +
                $"{MediaFailureCache.TtlFor(MediaFailureKind.NotAGame).TotalDays:0} days");
            try { NotAGameVerdictRecorded?.Invoke(); } catch { }
        }

        MediaResult? steamGridMedia = null;
        ArtworkSelection? steamGridFallback = null;
        string sgdbOverrideId = overrideEntry?.SteamGridDbGameId ?? "";
        if (_steamGridDbSource != null && (!string.IsNullOrWhiteSpace(sgdbOverrideId) || ((selectedArtwork == null || string.IsNullOrWhiteSpace(media.LogoUrl)) && !IsBlockedByFailureCache(failKey, "SteamGridDB", trace))))
        {
            try
            {
                steamGridMedia = await _steamGridDbSource.ResolveAsync(query, ct);
                MediaFailureCache.RecordFromStatus(failKey, "SteamGridDB", trace.GetSource("SteamGridDB"));
            }
            catch (Exception ex)
            {
                trace.SetSource("SteamGridDB", $"error: {ex.Message}");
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

        // Wikipedia
        MediaResult? wikiMedia = null;
        ArtworkSelection? wikiFallback = null;
        if (_wikiSource != null && (string.IsNullOrWhiteSpace(media.Description) || string.IsNullOrWhiteSpace(media.CoverUrl)))
        {
            if (!IsBlockedByFailureCache(failKey, "Wikipedia", trace))
            {
                try
                {
                    wikiMedia = await _wikiSource.ResolveAsync(query, ct);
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
                catch (Exception ex)
                {
                    trace.SetSource("Wikipedia", $"error: {ex.Message}");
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
            if (_localSource != null)
            {
                var localRes = await _localSource.ResolveAsync(query, ct);
                if (localRes != null)
                {
                    media.Source = localRes.Source;
                    media.HeroUrl = localRes.HeroUrl;
                    media.PosterUrl = localRes.PosterUrl;
                    media.LocalHeroPath = localRes.LocalHeroPath;
                    media.ImageSource = localRes.ImageSource;
                    media.DominantColor = localRes.DominantColor;
                    media.IsPanoramicBackground = localRes.IsPanoramicBackground;
                }
            }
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

    private static void CopyMetadata(MediaResult from, MediaResult to, bool overwrite)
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

    private static void FillMissingPieces(MediaResult from, MediaResult to, bool steamSupplied)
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

    private static bool IsSystemAction(string title) =>
        title.Equals("Open Location", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Open", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Back", StringComparison.OrdinalIgnoreCase) ||
        title.Equals("Games", StringComparison.OrdinalIgnoreCase);
}
