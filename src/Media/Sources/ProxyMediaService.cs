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
/// Optional media-proxy source (media chain step 2). When "Media Proxy URL" is set in
/// Settings the launcher asks the hosted worker (instead of using local API keys) to
/// resolve a game. Contract (see docs/PROXY.md and proxy/worker.js):
///
///   GET {base}/resolve?name={raw}&candidates={urlencoded json}   ->  GameMediaInfo JSON
///
/// The worker holds IGDB / SteamGridDB credentials as Cloudflare secrets, caches for
/// 24 hours, and rate-limits per IP. An empty or failing response is treated like any
/// other source failure: log the reason, continue the chain.
/// </summary>
public static class ProxyMediaService
{
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(10) };

    static ProxyMediaService()
    {
        Http.DefaultRequestHeaders.UserAgent.ParseAdd("RadialLauncher/4.0");
    }

    public static async Task<GameMediaInfo?> SearchCandidatesAsync(
        string rawName, IReadOnlyList<NameCandidate> candidates, CancellationToken ct, MediaLookupTrace? trace)
    {
        var settings = AppSettings.Current;
        if (!settings.HasMediaProxy)
        {
            trace?.SetSource("Proxy", "skipped: no Media Proxy URL in Settings");
            return null;
        }
        string baseUrl = AppSettings.NormalizeProxyUrl(settings.MediaProxyUrl);
        if (candidates.Count == 0) return null;

        try
        {
            var payload = new
            {
                name = rawName,
                candidates = candidates.Select(c => c.Name).ToArray()
            };
            string jsonPayload = JsonSerializer.Serialize(payload);
            string url = baseUrl.TrimEnd('/') + "/resolve?name=" +
                         Uri.EscapeDataString(rawName) + "&candidates=" + Uri.EscapeDataString(jsonPayload);

            using var response = await Http.GetAsync(url, ct);
            if (!response.IsSuccessStatusCode)
            {
                trace?.SetSource("Proxy", DescribeHttpStatus((int)response.StatusCode));
                return null;
            }

            string body = await response.Content.ReadAsStringAsync(ct);
            if (string.IsNullOrWhiteSpace(body))
            {
                trace?.SetSource("Proxy", "empty response");
                return null;
            }

            using var document = JsonDocument.Parse(body);
            JsonElement root = document.RootElement;
            if (root.ValueKind == JsonValueKind.Object && root.TryGetProperty("data", out var dataEl))
                root = dataEl.Clone();

            var media = MapToMediaInfo(root, rawName);
            if (media == null)
            {
                trace?.SetSource("Proxy", "response did not contain a usable game object");
                return null;
            }

            trace?.SetSource("Proxy",
                $"resolved via proxy: image={(string.IsNullOrWhiteSpace(media.ImageSource) ? "none" : media.ImageSource)}, " +
                $"video={(string.IsNullOrWhiteSpace(media.VideoUrl) ? "none" : media.VideoSource)}, " +
                $"description={(string.IsNullOrWhiteSpace(media.Description) ? "none" : "yes")}");
            return media;
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            trace?.SetSource("Proxy", $"network: {ex.GetType().Name}");
            return null;
        }
    }

    private static GameMediaInfo? MapToMediaInfo(JsonElement root, string rawName)
    {
        if (root.ValueKind != JsonValueKind.Object) return null;
        if (root.TryGetProperty("found", out var foundProp) && foundProp.ValueKind == JsonValueKind.False)
            return null;

        string title = root.TryGetProperty("title", out var titleProp) && titleProp.ValueKind == JsonValueKind.String
            ? titleProp.GetString() ?? rawName : rawName;
        if (string.IsNullOrWhiteSpace(title)) return null;

        var media = new GameMediaInfo
        {
            Title = title,
            Genre = root.TryGetProperty("genre", out var genreProp) && genreProp.ValueKind == JsonValueKind.String
                ? genreProp.GetString() ?? "Game" : "Game",
            Description = root.TryGetProperty("description", out var descProp) && descProp.ValueKind == JsonValueKind.String
                ? descProp.GetString() ?? "" : "",
            Source = "Proxy",
            CachedAt = DateTime.UtcNow,
            LookupVersion = SteamMediaService.CurrentLookupVersion
        };

        media.LogoUrl = ReadString(root, "logoUrl");
        media.CoverUrl = ReadString(root, "coverUrl");
        media.PosterUrl = ReadString(root, "posterUrl");

        if (root.TryGetProperty("video", out var videoEl) && videoEl.ValueKind == JsonValueKind.Object)
        {
            media.VideoUrl = ReadString(videoEl, "url");
            media.VideoType = ReadString(videoEl, "type");
            media.VideoSource = string.IsNullOrWhiteSpace(media.VideoUrl) ? "" : "Proxy";
            if (videoEl.TryGetProperty("alternatives", out var alts) && alts.ValueKind == JsonValueKind.Array)
            {
                foreach (var alt in alts.EnumerateArray())
                {
                    string id = alt.ValueKind == JsonValueKind.String ? alt.GetString() ?? "" : "";
                    if (!string.IsNullOrWhiteSpace(id) && !media.VideoIds.Contains(id))
                        media.VideoIds.Add(id);
                }
            }
        }

        if (root.TryGetProperty("backgroundCandidates", out var bgs) && bgs.ValueKind == JsonValueKind.Array)
        {
            foreach (var bg in bgs.EnumerateArray())
            {
                string url = bg.ValueKind == JsonValueKind.String ? bg.GetString() ?? "" : ReadString(bg, "url");
                if (string.IsNullOrWhiteSpace(url)) continue;
                media.BackgroundCandidates.Add(new GameMediaImageCandidate
                {
                    Url = url,
                    Source = bg.ValueKind == JsonValueKind.Object
                        ? ReadString(bg, "source") is { Length: > 0 } s ? s : "Proxy" : "Proxy",
                    Width = bg.ValueKind == JsonValueKind.Object && bg.TryGetProperty("width", out var w) &&
                            w.ValueKind == JsonValueKind.Number && w.TryGetInt32(out int width) ? width : 0,
                    Height = bg.ValueKind == JsonValueKind.Object && bg.TryGetProperty("height", out var h) &&
                             h.ValueKind == JsonValueKind.Number && h.TryGetInt32(out int height) ? height : 0,
                    IsPanoramicFallback = bg.ValueKind == JsonValueKind.Object &&
                                          bg.TryGetProperty("panoramic", out var p) && p.ValueKind == JsonValueKind.True
                });
            }
        }

        return media;
    }

    private static string ReadString(JsonElement element, string name) =>
        element.ValueKind == JsonValueKind.Object &&
        element.TryGetProperty(name, out var prop) &&
        prop.ValueKind == JsonValueKind.String
            ? prop.GetString() ?? ""
            : "";

    private static string DescribeHttpStatus(int status) => status switch
    {
        401 or 403 => "invalid key (401/403)",
        429 => "rate limited (429)",
        _ => $"HTTP {status}"
    };
}
