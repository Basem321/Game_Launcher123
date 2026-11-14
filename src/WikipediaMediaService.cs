#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

/// <summary>
/// Keyless Wikipedia source (media chain step 5). Provides a cover image and a
/// short description only — never video or logo. Requires a >= 0.85 name match.
/// Requests carry a clear User-Agent identifying the application.
/// </summary>
public static class WikipediaMediaService
{
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(8) };

    static WikipediaMediaService()
    {
        Http.DefaultRequestHeaders.UserAgent.ParseAdd("RadialLauncher/4.0 (game launcher; media metadata)");
        Http.DefaultRequestHeaders.UserAgent.ParseAdd("RadialLauncher/4.0");
    }

    public static async Task<GameMediaInfo?> SearchCandidatesAsync(
        string rawName, IReadOnlyList<NameCandidate> candidates, CancellationToken ct, MediaLookupTrace? trace)
    {
        if (candidates.Count == 0) return null;
        int queried = 0;

        foreach (var candidate in candidates.Take(3))
        {
            ct.ThrowIfCancellationRequested();
            string name = candidate.Name.Trim();
            if (name.Length < 3) continue;
            queried++;

            string url = "https://en.wikipedia.org/w/api.php?action=query&format=json&formatversion=2" +
                         "&generator=search&gsrsearch=" + Uri.EscapeDataString(name + " video game") +
                         "&gsrlimit=3&prop=pageimages%7Cextracts&piprop=original" +
                         "&exintro=1&explaintext=1&redirects=1";

            try
            {
                using var response = await Http.GetAsync(url, ct);
                if (!response.IsSuccessStatusCode)
                {
                    trace?.SetSource("Wikipedia", DescribeHttpStatus((int)response.StatusCode));
                    continue;
                }

                using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
                if (!document.RootElement.TryGetProperty("query", out var query) ||
                    !query.TryGetProperty("pages", out var pages) ||
                    pages.ValueKind != JsonValueKind.Array)
                {
                    trace?.SetSource("Wikipedia", $"no result for candidate '{name}'");
                    continue;
                }

                JsonElement? best = null;
                double bestScore = 0;
                foreach (var page in pages.EnumerateArray())
                {
                    if (!page.TryGetProperty("title", out var titleProp)) continue;
                    string title = titleProp.GetString() ?? "";
                    if (string.IsNullOrWhiteSpace(title)) continue;
                    if (!NameMatchRules.IsAccepted(candidate, title, rawName, out double score) || score < 0.85)
                        continue;
                    if (score > bestScore)
                    {
                        bestScore = score;
                        best = page.Clone();
                    }
                }

                if (!best.HasValue)
                {
                    trace?.SetSource("Wikipedia", $"no page reached the 0.85 threshold for candidate '{name}'");
                    continue;
                }

                var media = MapToMediaInfo(best.Value, rawName);
                trace?.SetSource("Wikipedia",
                    $"matched page '{media.Title}' ({bestScore:P0}) with candidate '{name}' after {queried} search(es); " +
                    $"cover={(string.IsNullOrWhiteSpace(media.CoverUrl) ? "none" : "yes")}, description={(string.IsNullOrWhiteSpace(media.Description) ? "none" : "yes")}");
                return media;
            }
            catch (OperationCanceledException) { throw; }
            catch (Exception ex)
            {
                trace?.SetSource("Wikipedia", $"network: {ex.GetType().Name} (candidate '{name}')");
            }
        }

        trace?.SetSource("Wikipedia", $"no qualifying page after {queried} candidate search(es)");
        return null;
    }

    private static GameMediaInfo MapToMediaInfo(JsonElement page, string fallbackTitle)
    {
        string title = page.TryGetProperty("title", out var titleProp) ? titleProp.GetString() ?? fallbackTitle : fallbackTitle;
        string description = page.TryGetProperty("extract", out var extractProp) ? extractProp.GetString() ?? "" : "";
        string coverUrl = "";
        if (page.TryGetProperty("originalimage", out var imageProp) &&
            imageProp.TryGetProperty("source", out var sourceProp))
        {
            coverUrl = sourceProp.GetString() ?? "";
        }
        else if (page.TryGetProperty("thumbnail", out var thumbProp) &&
                 thumbProp.TryGetProperty("source", out var thumbSource))
        {
            coverUrl = thumbSource.GetString() ?? "";
        }

        var media = new GameMediaInfo
        {
            Title = title,
            Genre = "Game",
            Description = description.Trim(),
            Source = "Wikipedia",
            CachedAt = DateTime.UtcNow,
            LookupVersion = SteamMediaService.CurrentLookupVersion
        };
        if (!string.IsNullOrWhiteSpace(coverUrl))
        {
            media.CoverUrl = coverUrl;
            media.BackgroundCandidates.Add(new GameMediaImageCandidate
            {
                Url = coverUrl,
                Source = "Wikipedia originalimage"
            });
        }
        return media;
    }

    private static string DescribeHttpStatus(int status) => status switch
    {
        429 => "rate limited (429)",
        _ => $"HTTP {status}"
    };
}
