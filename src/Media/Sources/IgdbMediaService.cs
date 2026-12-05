#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher;

public sealed class IgdbMediaService
{
    private readonly HttpClient _http;
    private readonly Func<AppSettings> _settingsProvider;
    private readonly SemaphoreSlim _rateLock = new(1, 1);
    private DateTime _lastRequestTime = DateTime.MinValue;

    private string? _token;
    private string? _tokenClientId;
    private DateTime _tokenExpiresAt = DateTime.MinValue;
    private readonly SemaphoreSlim _tokenSemaphore = new(1, 1);

    public IgdbMediaService(HttpClient httpClient, Func<AppSettings>? settingsProvider = null)
    {
        _http = httpClient ?? throw new ArgumentNullException(nameof(httpClient));
        _settingsProvider = settingsProvider ?? (() => AppSettings.Current);
    }

    public void InvalidateToken()
    {
        _tokenSemaphore.Wait();
        try
        {
            _token = null;
            _tokenClientId = null;
            _tokenExpiresAt = DateTime.MinValue;
        }
        finally
        {
            _tokenSemaphore.Release();
        }
    }

    public async Task EnsureTokenAsync(string clientId, string clientSecret, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(clientId) || string.IsNullOrWhiteSpace(clientSecret))
            throw new ArgumentException("Client ID and Client Secret cannot be empty.");

        string trimmedId = clientId.Trim();
        string trimmedSec = clientSecret.Trim();

        await _tokenSemaphore.WaitAsync(ct);
        try
        {
            if (!string.IsNullOrEmpty(_token) && _tokenClientId == trimmedId && DateTime.UtcNow < _tokenExpiresAt)
                return;

            var form = new Dictionary<string, string>
            {
                { "client_id", trimmedId },
                { "client_secret", trimmedSec },
                { "grant_type", "client_credentials" }
            };

            using var req = new HttpRequestMessage(HttpMethod.Post, "https://id.twitch.tv/oauth2/token")
            {
                Content = new FormUrlEncodedContent(form)
            };

            using var res = await _http.SendAsync(req, ct);
            res.EnsureSuccessStatusCode();

            using var doc = JsonDocument.Parse(await res.Content.ReadAsStringAsync(ct));
            var root = doc.RootElement;
            string token = root.GetProperty("access_token").GetString() ?? "";
            int expiresIn = root.GetProperty("expires_in").GetInt32();

            _token = token;
            _tokenClientId = trimmedId;
            // Renew 5 minutes before expiration (with min 60s window)
            _tokenExpiresAt = DateTime.UtcNow.AddSeconds(Math.Max(60, expiresIn - 300));
        }
        finally
        {
            _tokenSemaphore.Release();
        }
    }

    /// <summary>Looks a game up by its numeric IGDB id ("Fix match" manual override).</summary>
    public async Task<GameMediaInfo?> SearchByIdAsync(
        string igdbGameId, string rawName, CancellationToken ct, MediaLookupTrace? trace)
    {
        var settings = _settingsProvider();
        if (!settings.HasIgdbCredentials)
        {
            trace?.SetSource("IGDB", "skipped: missing key");
            return null;
        }
        if (string.IsNullOrWhiteSpace(igdbGameId) || !long.TryParse(igdbGameId.Trim(), out long id) || id <= 0)
        {
            trace?.SetSource("IGDB", "skipped: invalid IGDB id in override");
            return null;
        }

        try
        {
            await EnsureTokenAsync(settings.IgdbClientId, settings.IgdbClientSecret, ct);
            string body = $"fields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id;\nwhere id = {id};";
            using var response = await ExecuteWithRateLimitAsync(
                "https://api.igdb.com/v4/games", body, settings.IgdbClientId, settings.IgdbClientSecret, ct);
            if (response == null)
            {
                trace?.SetSource("IGDB", "rate limited (429 after retries)");
                return null;
            }
            if (!response.IsSuccessStatusCode)
            {
                trace?.SetSource("IGDB", DescribeHttpStatus(response.StatusCode));
                return null;
            }
            using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            if (document.RootElement.ValueKind != JsonValueKind.Array || document.RootElement.GetArrayLength() == 0)
            {
                trace?.SetSource("IGDB", $"id {id} returned no game");
                return null;
            }
            var media = MapToMediaInfo(document.RootElement[0], rawName);
            media.IgdbGameId = id.ToString();
            trace?.SetSource("IGDB", $"manual override id {id} -> {media.Title}; artwork={media.BackgroundCandidates.Count}, video={(string.IsNullOrWhiteSpace(media.VideoUrl) ? "none" : "YouTube")}");
            return media;
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            trace?.SetSource("IGDB", DescribeRequestFailure(ex));
            return null;
        }
    }

    /// <summary>Maps an HTTP status code to the fixed public message set (never echoes bodies,
    /// so credentials or provider payloads cannot leak into logs).</summary>
    private static string DescribeHttpStatus(HttpStatusCode status) =>
        status switch
        {
            HttpStatusCode.Unauthorized => "invalid key (401)",
            HttpStatusCode.Forbidden => "invalid key (403)",
            (HttpStatusCode)400 => "invalid key (400)",
            (HttpStatusCode)429 => "rate limited (429)",
            _ => $"HTTP {(int)status}"
        };

    public async Task<GameMediaInfo?> SearchCandidatesAsync(
        string rawName, IReadOnlyList<NameCandidate> candidates, CancellationToken ct, MediaLookupTrace? trace)
    {
        var settings = _settingsProvider();
        if (!settings.HasIgdbCredentials)
        {
            trace?.SetSource("IGDB", "skipped: missing key");
            return null;
        }
        if (candidates.Count == 0) return null;

        try
        {
            await EnsureTokenAsync(settings.IgdbClientId, settings.IgdbClientSecret, ct);
            int queried = 0;

            foreach (var candidate in candidates.Take(6))
            {
                ct.ThrowIfCancellationRequested();
                string clean = NameCleaner.Clean(candidate.Name);
                if (clean.Length < 2) continue;
                queried++;

                string escaped = EscapeSearchLiteral(clean);
                string body = $"search \"{escaped}\";\n" +
                              "fields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id;\n" +
                              "where version_parent = null;\n" +
                              "limit 5;";

                using var response = await ExecuteWithRateLimitAsync(
                    "https://api.igdb.com/v4/games", body, settings.IgdbClientId, settings.IgdbClientSecret, ct);
                if (response == null)
                {
                    trace?.SetSource("IGDB", "rate limited (429 after retries)");
                    return null;
                }
                if (!response.IsSuccessStatusCode)
                {
                    trace?.SetSource("IGDB", DescribeHttpStatus(response.StatusCode) +
                        $" (Client ID {AppSettings.MaskSecret(settings.IgdbClientId)})");
                    return null;
                }
                using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
                var best = PickCandidateMatch(document.RootElement, candidate, rawName, out double similarity);
                if (!best.HasValue) continue;

                string matchedName = best.Value.TryGetProperty("name", out var nameProperty)
                    ? nameProperty.GetString() ?? "" : "";
                var matchedMedia = MapToMediaInfo(best.Value, rawName);
                trace?.SetSource("IGDB", $"matched {matchedName} ({similarity:P0}) with candidate '{candidate.Name}' after {queried} candidate search(es); artwork={matchedMedia.BackgroundCandidates.Count}, video={(string.IsNullOrWhiteSpace(matchedMedia.VideoUrl) ? "none" : "YouTube")}");
                return matchedMedia;
            }

            trace?.SetSource("IGDB", $"no match after {queried} candidate searches (required similarity 0.80 or 0.95 for reduced names)");
            return null;
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            trace?.SetSource("IGDB", DescribeRequestFailure(ex) +
                $" (Client ID {AppSettings.MaskSecret(settings.IgdbClientId)})");
            return null;
        }
    }

    /// <summary>Searches IGDB for candidate entries and returns (id, name) options for
    /// the "Fix match" dialog. Lighter than a full media lookup: one search per call.</summary>
    public async Task<List<(string Id, string Name)>> SearchIdOptionsAsync(string query, CancellationToken ct)
    {
        var options = new List<(string Id, string Name)>();
        var settings = _settingsProvider();
        if (!settings.HasIgdbCredentials) return options;

        string clean = NameCleaner.Clean(query);
        if (clean.Length < 2) return options;

        try
        {
            await EnsureTokenAsync(settings.IgdbClientId, settings.IgdbClientSecret, ct);
            string escaped = EscapeSearchLiteral(clean);
            string body = $"search \"{escaped}\";\nfields name;\nlimit 10;";
            using var response = await ExecuteWithRateLimitAsync(
                "https://api.igdb.com/v4/games", body, settings.IgdbClientId, settings.IgdbClientSecret, ct);
            if (response == null || !response.IsSuccessStatusCode) return options;

            using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            if (document.RootElement.ValueKind != JsonValueKind.Array) return options;
            foreach (var item in document.RootElement.EnumerateArray())
            {
                if (!item.TryGetProperty("id", out var idProp) || !item.TryGetProperty("name", out var nameProp))
                    continue;
                string idText = idProp.ValueKind == JsonValueKind.Number && idProp.TryGetInt64(out long gameId)
                    ? gameId.ToString() : idProp.ToString();
                string name = nameProp.GetString() ?? "";
                if (string.IsNullOrWhiteSpace(idText) || string.IsNullOrWhiteSpace(name)) continue;
                if (!options.Exists(o => o.Id == idText)) options.Add((idText, name));
            }
        }
        catch (OperationCanceledException) { throw; }
        catch { }
        return options;
    }

    private static JsonElement? PickCandidateMatch(JsonElement root, NameCandidate candidate, string rawName, out double similarity)
    {
        JsonElement? best = null;
        similarity = 0;
        if (root.ValueKind != JsonValueKind.Array) return null;
        foreach (var item in root.EnumerateArray())
        {
            string title = item.TryGetProperty("name", out var name) ? name.GetString() ?? "" : "";
            if (!NameMatchRules.IsAccepted(candidate, title, rawName, out double score)) continue;
            if (best == null || score > similarity)
            {
                best = item;
                similarity = score;
            }
        }
        return best;
    }

    private static string DescribeRequestFailure(Exception exception)
    {
        if (exception is HttpRequestException httpRequest && httpRequest.StatusCode is { } status)
            return DescribeHttpStatus(status);
        if (exception is HttpRequestException || exception is TaskCanceledException) return $"network: {exception.GetType().Name}";
        return $"request failed: {exception.GetType().Name}";
    }

    public static string EscapeSearchLiteral(string value) =>
        (value ?? string.Empty)
            .Replace("\\", "\\\\", StringComparison.Ordinal)
            .Replace("\"", "\\\"", StringComparison.Ordinal)
            .Replace("\r", " ", StringComparison.Ordinal)
            .Replace("\n", " ", StringComparison.Ordinal);

    public static JsonElement? PickBestMatch(JsonElement root, string cleanName)
        => PickBestMatch(root, cleanName, 0.80);

    public static JsonElement? PickBestMatch(JsonElement root, string cleanName, double threshold)
    {
        if (root.ValueKind != JsonValueKind.Array || root.GetArrayLength() == 0)
            return null;

        double highestSim = 0.0;
        JsonElement? bestElement = null;

        foreach (var item in root.EnumerateArray())
        {
            if (!item.TryGetProperty("name", out var nProp))
                continue;

            string name = nProp.GetString() ?? "";
            if (string.IsNullOrWhiteSpace(name))
                continue;

            string cleanedItemName = NameCleaner.Clean(name);
            double sim = NameCleaner.LevenshteinSimilarity(cleanName, cleanedItemName);

            // Exact match bonus
            if (cleanName.Equals(cleanedItemName, StringComparison.OrdinalIgnoreCase))
                sim = 1.0;

            if (sim > highestSim)
            {
                highestSim = sim;
                bestElement = item;
            }
        }

        if (highestSim >= threshold)
            return bestElement;

        return null;
    }

    public static GameMediaInfo MapToMediaInfo(JsonElement item, string fallbackTitle)
    {
        string title = item.TryGetProperty("name", out var nProp) ? nProp.GetString() ?? fallbackTitle : fallbackTitle;
        string desc = item.TryGetProperty("summary", out var sProp) ? sProp.GetString() ?? "" : "";

        // Genres
        string genre = "Game";
        if (item.TryGetProperty("genres", out var gProp) && gProp.ValueKind == JsonValueKind.Array)
        {
            var gNames = new List<string>();
            foreach (var g in gProp.EnumerateArray())
            {
                if (g.TryGetProperty("name", out var gnProp) && !string.IsNullOrWhiteSpace(gnProp.GetString()))
                    gNames.Add(gnProp.GetString()!);
            }
            if (gNames.Count > 0)
                genre = string.Join(" / ", gNames);
        }

        // Cover
        string coverUrl = "";
        if (item.TryGetProperty("cover", out var cProp) && cProp.TryGetProperty("image_id", out var cImgProp))
        {
            string id = cImgProp.GetString() ?? "";
            if (!string.IsNullOrEmpty(id))
                coverUrl = $"https://images.igdb.com/igdb/image/upload/t_cover_big/{id}.jpg";
        }

        // Prefer official artworks, then screenshots. t_1080p is the highest stable IGDB
        // landscape preset; retain alternates so low-resolution files can be skipped.
        var backgroundCandidates = new List<GameMediaImageCandidate>();
        AddImageCandidates(item, "artworks", "IGDB artwork", backgroundCandidates);
        AddImageCandidates(item, "screenshots", "IGDB screenshot", backgroundCandidates);
        string heroUrl = backgroundCandidates.FirstOrDefault()?.Url ?? "";

        if (string.IsNullOrEmpty(heroUrl))
            heroUrl = coverUrl;

        // Videos: YouTube trailer ids. Keep up to three so the hero card can fall back
        // to the next embeddable one when the first is blocked.
        var videoIds = new List<string>();
        if (item.TryGetProperty("videos", out var vidProp) &&
            vidProp.ValueKind == JsonValueKind.Array)
        {
            foreach (var v in vidProp.EnumerateArray())
            {
                if (!v.TryGetProperty("video_id", out var vIdProp)) continue;
                string id = vIdProp.GetString() ?? "";
                if (string.IsNullOrWhiteSpace(id) || videoIds.Contains(id)) continue;
                videoIds.Add(id);
                if (videoIds.Count >= 3) break;
            }
        }
        string videoType = videoIds.Count > 0 ? "youtube" : "";

        return new GameMediaInfo
        {
            Title = title,
            Genre = genre,
            Description = desc,
            CoverUrl = coverUrl,
            HeroUrl = heroUrl,
            PosterUrl = !string.IsNullOrEmpty(heroUrl) ? heroUrl : coverUrl,
            VideoUrl = videoIds.Count > 0 ? videoIds[0] : "",
            VideoType = videoType,
            VideoIds = videoIds,
            Source = "IGDB",
            CachedAt = DateTime.UtcNow,
            LookupVersion = SteamMediaService.CurrentLookupVersion,
            BackgroundCandidates = backgroundCandidates,
            ImageSource = backgroundCandidates.Count > 0 ? "IGDB" : "",
            VideoSource = !string.IsNullOrWhiteSpace(videoType) ? "IGDB" : ""
        };
    }

    private static void AddImageCandidates(JsonElement item, string field, string source,
        List<GameMediaImageCandidate> candidates)
    {
        if (!item.TryGetProperty(field, out var images) || images.ValueKind != JsonValueKind.Array) return;
        foreach (var image in images.EnumerateArray())
        {
            if (!image.TryGetProperty("image_id", out var idProperty)) continue;
            string id = idProperty.GetString() ?? "";
            if (string.IsNullOrWhiteSpace(id)) continue;
            candidates.Add(new GameMediaImageCandidate
            {
                Url = $"https://images.igdb.com/igdb/image/upload/t_1080p/{id}.jpg",
                Source = source
            });
            candidates.Add(new GameMediaImageCandidate
            {
                Url = $"https://images.igdb.com/igdb/image/upload/t_screenshot_huge/{id}.jpg",
                Source = source + " huge"
            });
        }
    }

    private async Task<HttpResponseMessage?> ExecuteWithRateLimitAsync(
        string url, string body, string clientId, string clientSecret, CancellationToken ct)
    {
        int rateLimitRetries = 0;
        bool authenticationRetried = false;
        while (true)
        {
            ct.ThrowIfCancellationRequested();

            await _rateLock.WaitAsync(ct);
            try
            {
                // Enforce max 4 requests per second (at least 260ms between calls)
                var elapsed = DateTime.UtcNow - _lastRequestTime;
                if (elapsed < TimeSpan.FromMilliseconds(260))
                {
                    int delayMs = 260 - (int)elapsed.TotalMilliseconds;
                    if (delayMs > 0)
                        await Task.Delay(delayMs, ct);
                }

                _lastRequestTime = DateTime.UtcNow;
            }
            finally
            {
                _rateLock.Release();
            }

            string token = await GetTokenSnapshotAsync(clientId, clientSecret, ct);
            using var req = new HttpRequestMessage(HttpMethod.Post, url)
            {
                Content = new StringContent(body)
            };
            req.Headers.Add("Client-ID", clientId);
            req.Headers.Authorization = new System.Net.Http.Headers.AuthenticationHeaderValue("Bearer", token);

            var res = await _http.SendAsync(req, ct);

            if (res.StatusCode == (HttpStatusCode)429) // Too Many Requests
            {
                if (rateLimitRetries >= 2)
                {
                    res.Dispose();
                    return null;
                }
                // Exponential backoff: 1000ms, 2000ms.
                int waitMs = (rateLimitRetries + 1) * 1000;
                rateLimitRetries++;
                res.Dispose();
                await Task.Delay(waitMs, ct);
                continue;
            }

            if (res.StatusCode == HttpStatusCode.Unauthorized && !authenticationRetried)
            {
                res.Dispose();
                await InvalidateTokenIfCurrentAsync(token, ct);
                authenticationRetried = true;
                await EnsureTokenAsync(clientId, clientSecret, ct);
                continue;
            }

            return res;
        }
    }

    private async Task<string> GetTokenSnapshotAsync(
        string clientId, string clientSecret, CancellationToken ct)
    {
        for (int attempt = 0; attempt < 2; attempt++)
        {
            await EnsureTokenAsync(clientId, clientSecret, ct);
            await _tokenSemaphore.WaitAsync(ct);
            try
            {
                if (!string.IsNullOrEmpty(_token) && _tokenClientId == clientId.Trim() &&
                    DateTime.UtcNow < _tokenExpiresAt)
                    return _token;
            }
            finally
            {
                _tokenSemaphore.Release();
            }
        }
        throw new InvalidOperationException("IGDB token is unavailable.");
    }

    private async Task InvalidateTokenIfCurrentAsync(string token, CancellationToken ct)
    {
        await _tokenSemaphore.WaitAsync(ct);
        try
        {
            if (string.Equals(_token, token, StringComparison.Ordinal))
            {
                _token = null;
                _tokenClientId = null;
                _tokenExpiresAt = DateTime.MinValue;
            }
        }
        finally
        {
            _tokenSemaphore.Release();
        }
    }

    public async Task<(bool success, string message)> TestConnectionAsync(
        string clientId, string clientSecret, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(clientId) || string.IsNullOrWhiteSpace(clientSecret))
            return (false, "missing key");

        try
        {
            await EnsureTokenAsync(clientId.Trim(), clientSecret.Trim(), ct);

            using var response = await ExecuteWithRateLimitAsync(
                "https://api.igdb.com/v4/games", "fields id; limit 1;", clientId.Trim(), clientSecret.Trim(), ct);
            if (response == null)
                return (false, "rate limited (429)");
            if (response.IsSuccessStatusCode)
            {
                return (true, "OK");
            }

            int status = (int)response.StatusCode;
            return (false, ClassifyHttpStatus(status, $"HTTP {status}"));
        }
        catch (OperationCanceledException)
        {
            return (false, "network error (timeout)");
        }
        catch (Exception ex)
        {
            return (false, $"network error ({ex.GetType().Name})");
        }
    }

    /// <summary>Maps an HTTP status or exception to the fixed public message set:
    /// invalid key (401/403) / rate limited (429) / network error. Never echoes response bodies,
    /// so credentials or provider payloads cannot leak into logs or UI text.</summary>
    public static string ClassifyHttpStatus(int status, string fallback) =>
        status switch
        {
            401 => "invalid key (401)",
            403 => "invalid key (403)",
            400 => "invalid key (400)",
            429 => "rate limited (429)",
            _ => fallback
        };
}

