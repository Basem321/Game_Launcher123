#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Naming;

namespace RadialLauncher.Media.Sources;

/// <summary>Media source resolving official store data, artwork, and trailers from Steam Store API.</summary>
public class SteamMediaSource : IMediaSource
{
    private readonly HttpClient _http;

    private sealed record SteamSearchHit(string AppId, string Name, double Similarity, bool Reduced);
    private sealed record NameMatch(double Similarity, bool Accepted, bool Reduced);

    public string Name => "Steam";

    public SteamMediaSource(HttpClient? http = null)
    {
        _http = http ?? new HttpClient { Timeout = TimeSpan.FromSeconds(7) };
    }

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        var (media, _) = await ResolveWithStatusAsync(query, ct);
        return media;
    }

    public async Task<(MediaResult? Media, string Status)> ResolveWithStatusAsync(MediaQuery query, CancellationToken ct)
    {
        string? trustedAppId = query.SteamAppId;
        string key = SteamMediaService.CleanGameTitle(query.Title);
        if (string.IsNullOrWhiteSpace(trustedAppId) && SteamMediaService.AppIdCache.TryGetValue(key, out string? cachedAppId))
            trustedAppId = cachedAppId;

        var candidates = query.Candidates;
        if (candidates.Count == 0)
            candidates = NameCandidateGenerator.Generate(query.Title, 5);

        if (!string.IsNullOrWhiteSpace(trustedAppId))
        {
            return await ReadSteamAppAsync(query.Title, trustedAppId, candidates, ct);
        }
        else
        {
            return await SearchSteamAsync(query.Title, key, candidates, ct);
        }
    }

    public async Task<(MediaResult? Media, string Status)> SearchSteamAsync(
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
                using var response = await _http.GetAsync(url, ct);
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
        var verified = new List<(MediaResult Media, SteamSearchHit Hit)>();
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

    public async Task<(MediaResult? Media, string Status)> ReadSteamAppAsync(
        string originalName, string appId, IReadOnlyList<NameCandidate> candidates, CancellationToken ct)
    {
        if (!long.TryParse(appId, out _)) return (null, "invalid AppID");
        try
        {
            string url = $"https://store.steampowered.com/api/appdetails?appids={Uri.EscapeDataString(appId)}&l=english";
            using var response = await _http.GetAsync(url, ct);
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

            var media = new MediaResult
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
}
