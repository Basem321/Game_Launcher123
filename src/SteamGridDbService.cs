#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher;

public static class SteamGridDbService
{
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(8) };
    private static readonly SemaphoreSlim RequestLock = new(1, 1);
    private static DateTime _lastRequest = DateTime.MinValue;
    private sealed record SearchHit(int Id, string Name, double Similarity, bool Reduced);

    public static async Task<GameMediaInfo?> SearchAsync(
        string originalName, IReadOnlyList<NameCandidate> candidates,
        CancellationToken ct, MediaLookupTrace trace)
    {
        string apiKey = AppSettings.Current.SteamGridDbApiKey;
        if (string.IsNullOrWhiteSpace(apiKey))
        {
            trace.SetSource("SteamGridDB", "skipped: missing key");
            return null;
        }

        var hits = new List<SearchHit>();
        int searched = 0;
        foreach (var candidate in candidates.Take(5))
        {
            ct.ThrowIfCancellationRequested();
            searched++;
            string url = "https://www.steamgriddb.com/api/v2/search/autocomplete/" + Uri.EscapeDataString(candidate.Name);
            try
            {
                using var response = await SendAsync(HttpMethod.Get, url, apiKey, ct);
                if (!response.IsSuccessStatusCode)
                {
                    if ((int)response.StatusCode is 401 or 403 or 429)
                        trace.SetSource("SteamGridDB", DescribeHttpStatus(response.StatusCode) +
                            $" (key {AppSettings.MaskSecret(apiKey)})");
                    continue;
                }
                using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
                if (!document.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Array)
                    continue;

                foreach (var game in data.EnumerateArray())
                {
                    if (!game.TryGetProperty("id", out var idProperty) || !idProperty.TryGetInt32(out int id) || id <= 0)
                        continue;
                    string name = game.TryGetProperty("name", out var nameProperty) ? nameProperty.GetString() ?? "" : "";
                    double similarity = NameCleaner.LevenshteinSimilarity(candidate.Name, name);
                    double threshold = candidate.Reduced ? 0.95 : 0.80;
                    if (similarity >= threshold)
                        hits.Add(new SearchHit(id, name, similarity, candidate.Reduced));
                }
            }
            catch (OperationCanceledException) { throw; }
            catch (Exception ex)
            {
                trace.SetSource("SteamGridDB", $"network: {ex.GetType().Name} (candidate '{candidate.Name}')");
            }
        }

        var orderedHits = hits.GroupBy(h => h.Id).Select(g => g.OrderByDescending(h => h.Similarity).First())
            .OrderByDescending(h => h.Similarity).Take(2).ToArray();
        if (orderedHits.Length == 0)
        {
            trace.SetSource("SteamGridDB", $"no match after {searched} candidate searches (required similarity 0.80 or 0.95 for reduced names)");
            return null;
        }

        foreach (var hit in orderedHits)
        {
            ct.ThrowIfCancellationRequested();
            var media = await BuildMediaForGameIdAsync(hit.Id, apiKey, hit.Name, originalName, ct, trace);
            if (media != null) return media;
        }

        trace.SetSource("SteamGridDB", $"matched title but asset requests failed for {orderedHits.Length} result(s)");
        return null;
    }

    /// <summary>Fetches heroes/logos/grids for a known SteamGridDB game id ("Fix match" override).</summary>
    public static async Task<GameMediaInfo?> SearchByIdAsync(
        string steamGridDbGameId, string originalName, CancellationToken ct, MediaLookupTrace trace)
    {
        string apiKey = AppSettings.Current.SteamGridDbApiKey;
        if (string.IsNullOrWhiteSpace(apiKey))
        {
            trace.SetSource("SteamGridDB", "skipped: missing key");
            return null;
        }
        if (string.IsNullOrWhiteSpace(steamGridDbGameId) || !long.TryParse(steamGridDbGameId.Trim(), out long id) || id <= 0)
        {
            trace.SetSource("SteamGridDB", "skipped: invalid SteamGridDB id in override");
            return null;
        }

        var media = await BuildMediaForGameIdAsync(id, apiKey, "manual override", originalName, ct, trace);
        if (media != null)
            trace.SetSource("SteamGridDB", $"manual override id {id}; heroes={media.BackgroundCandidates.Count}, logo={(string.IsNullOrWhiteSpace(media.LogoUrl) ? "none" : "yes")}, cover={(string.IsNullOrWhiteSpace(media.CoverUrl) ? "none" : "yes")}");
        return media;
    }

    private static async Task<GameMediaInfo?> BuildMediaForGameIdAsync(
        long gameId, string apiKey, string matchedName, string originalName,
        CancellationToken ct, MediaLookupTrace trace)
    {
        try
        {
            string heroesUrl = $"https://www.steamgriddb.com/api/v2/heroes/game/{gameId}";
            string logosUrl = $"https://www.steamgriddb.com/api/v2/logos/game/{gameId}";
            string gridsUrl = $"https://www.steamgriddb.com/api/v2/grids/game/{gameId}";

            using var heroesResponse = await SendAsync(HttpMethod.Get, heroesUrl, apiKey, ct);
            using var logosResponse = await SendAsync(HttpMethod.Get, logosUrl, apiKey, ct);
            using var gridsResponse = await SendAsync(HttpMethod.Get, gridsUrl, apiKey, ct);

            foreach (var response in new[] { heroesResponse, logosResponse, gridsResponse })
            {
                if (!response.IsSuccessStatusCode && (int)response.StatusCode is 401 or 403 or 429)
                {
                    trace.SetSource("SteamGridDB", DescribeHttpStatus(response.StatusCode) +
                        $" (key {AppSettings.MaskSecret(apiKey)})");
                }
            }

            var heroAssets = heroesResponse.IsSuccessStatusCode
                ? await ReadAssetsAsync(heroesResponse, ct)
                : new List<SteamGridAsset>();
            var logoAssets = logosResponse.IsSuccessStatusCode
                ? await ReadAssetsAsync(logosResponse, ct)
                : new List<SteamGridAsset>();
            var gridAssets = gridsResponse.IsSuccessStatusCode
                ? await ReadAssetsAsync(gridsResponse, ct)
                : new List<SteamGridAsset>();

            var orderedHeroes = RankHeroes(heroAssets).Take(12).ToArray();
            SteamGridAsset? selectedHero = orderedHeroes.FirstOrDefault();
            SteamGridAsset? selectedLogo = PickBestLogo(logoAssets);
            SteamGridAsset? selectedGrid = PickBestGrid(gridAssets);

            var media = new GameMediaInfo
            {
                Title = originalName,
                Genre = "Game",
                Description = "",
                Source = "SteamGridDB",
                SteamGridDbGameId = gameId.ToString(),
                CachedAt = DateTime.UtcNow,
                LookupVersion = SteamMediaService.CurrentLookupVersion
            };
            foreach (var hero in orderedHeroes)
                media.BackgroundCandidates.Add(new GameMediaImageCandidate
                {
                    Url = hero.Url, Source = "SteamGridDB", Width = hero.Width,
                    Height = hero.Height, Score = hero.Score
                });
            if (selectedLogo != null) media.LogoUrl = selectedLogo.Url;
            if (selectedGrid != null) media.CoverUrl = selectedGrid.Url;
            media.HeroUrl = selectedHero?.Url ?? "";
            media.PosterUrl = selectedHero?.Url ?? selectedGrid?.Url ?? "";

            trace.SetSource("SteamGridDB", $"matched {matchedName} (id {gameId}); heroes={heroAssets.Count}, logos={logoAssets.Count}, grids={gridAssets.Count}");
            return media;
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            trace.SetSource("SteamGridDB", $"network: {ex.GetType().Name} (game id {gameId})");
            return null;
        }
    }

    /// <summary>Orders hero assets per spec: highest score first, then closest to 16:9,
    /// then largest pixel area. Public so the selection logic is unit-testable.</summary>
    public static IReadOnlyList<SteamGridAsset> RankHeroes(IEnumerable<SteamGridAsset> assets) =>
        assets
            .OrderByDescending(a => a.Score)
            .ThenBy(a => AspectDistance(a.Width, a.Height))
            .ThenByDescending(a => (long)a.Width * a.Height)
            .ToList();

    public static SteamGridAsset? PickBestLogo(IEnumerable<SteamGridAsset> assets) =>
        assets.OrderByDescending(a => a.Score).FirstOrDefault();

    public static SteamGridAsset? PickBestGrid(IEnumerable<SteamGridAsset> assets) =>
        assets.OrderByDescending(a => a.Score).FirstOrDefault();

    /// <summary>Maps an HTTP status code to the fixed public message set.</summary>
    public static string DescribeHttpStatus(System.Net.HttpStatusCode status) =>
        status switch
        {
            System.Net.HttpStatusCode.Unauthorized => "invalid key (401)",
            System.Net.HttpStatusCode.Forbidden => "invalid key (403)",
            (System.Net.HttpStatusCode)429 => "rate limited (429)",
            _ => $"HTTP {(int)status}"
        };

    /// <summary>SteamGridDB autocomplete options for the "Fix match" dialog.</summary>
    public static async Task<List<(string Id, string Name)>> SearchIdOptionsAsync(string query, CancellationToken ct)
    {
        var options = new List<(string Id, string Name)>();
        string apiKey = AppSettings.Current.SteamGridDbApiKey;
        if (string.IsNullOrWhiteSpace(apiKey)) return options;
        string clean = NameCleaner.Clean(query);
        if (clean.Length < 2) return options;

        string url = "https://www.steamgriddb.com/api/v2/search/autocomplete/" + Uri.EscapeDataString(clean);
        try
        {
            using var response = await SendAsync(HttpMethod.Get, url, apiKey, ct);
            if (!response.IsSuccessStatusCode) return options;
            using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
            if (!document.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Array)
                return options;
            foreach (var game in data.EnumerateArray())
            {
                if (!game.TryGetProperty("id", out var idProp) || !game.TryGetProperty("name", out var nameProp))
                    continue;
                if (!idProp.TryGetInt32(out int id) || id <= 0) continue;
                string name = nameProp.GetString() ?? "";
                if (string.IsNullOrWhiteSpace(name)) continue;
                string idText = id.ToString();
                if (!options.Exists(o => o.Id == idText)) options.Add((idText, name));
            }
        }
        catch (OperationCanceledException) { throw; }
        catch { }
        return options;
    }

    private static async Task<HttpResponseMessage> SendAsync(HttpMethod method, string url, string apiKey, CancellationToken ct)
    {
        await RequestLock.WaitAsync(ct);
        try
        {
            TimeSpan elapsed = DateTime.UtcNow - _lastRequest;
            if (elapsed < TimeSpan.FromMilliseconds(260))
                await Task.Delay(TimeSpan.FromMilliseconds(260) - elapsed, ct);
            _lastRequest = DateTime.UtcNow;
        }
        finally { RequestLock.Release(); }

        using var request = new HttpRequestMessage(method, url);
        request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", apiKey);
        return await Http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct);
    }

    public sealed class SteamGridAsset
    {
        public string Url { get; init; } = "";
        public int Width { get; init; }
        public int Height { get; init; }
        public double Score { get; init; }
    }

    private static async Task<List<SteamGridAsset>> ReadAssetsAsync(HttpResponseMessage response, CancellationToken ct)
    {
        using var document = JsonDocument.Parse(await response.Content.ReadAsStringAsync(ct));
        var assets = new List<SteamGridAsset>();
        if (!document.RootElement.TryGetProperty("data", out var data) || data.ValueKind != JsonValueKind.Array)
            return assets;

        foreach (var item in data.EnumerateArray())
        {
            if (IsTruthy(item, "nsfw") || IsTruthy(item, "humor")) continue;
            string url = item.TryGetProperty("url", out var urlProperty) ? urlProperty.GetString() ?? "" : "";
            if (string.IsNullOrWhiteSpace(url)) continue;
            assets.Add(new SteamGridAsset
            {
                Url = url,
                Width = ReadInt(item, "width"),
                Height = ReadInt(item, "height"),
                Score = ReadDouble(item, "score")
            });
        }
        return assets;
    }

    private static int ReadInt(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.TryGetInt32(out int result) ? result : 0;

    private static bool IsTruthy(JsonElement element, string name)
    {
        if (!element.TryGetProperty(name, out var value)) return false;
        if (value.ValueKind == JsonValueKind.True) return true;
        if (value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out int number)) return number != 0;
        return value.ValueKind == JsonValueKind.String &&
               (value.GetString()?.Equals("true", StringComparison.OrdinalIgnoreCase) == true || value.GetString() == "1");
    }

    private static double ReadDouble(JsonElement element, string name)
    {
        if (!element.TryGetProperty(name, out var value)) return 0;
        if (value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out double number)) return number;
        return double.TryParse(value.ToString(), System.Globalization.NumberStyles.Any,
            System.Globalization.CultureInfo.InvariantCulture, out number) ? number : 0;
    }

    private static double AspectDistance(int width, int height) =>
        width <= 0 || height <= 0 ? double.MaxValue : Math.Abs((double)width / height - 16.0 / 9.0);

    /// <summary>Single lightweight authenticated request ("Test keys" in Settings).
    /// Reports OK / invalid key (401/403) / rate limited (429) / network error / missing key.</summary>
    public static async Task<(bool success, string message)> TestConnectionAsync(string apiKey, CancellationToken ct)
    {
        if (string.IsNullOrWhiteSpace(apiKey))
            return (false, "missing key");

        try
        {
            using var response = await SendAsync(HttpMethod.Get,
                "https://www.steamgriddb.com/api/v2/me", apiKey.Trim(), ct);
            if (response.IsSuccessStatusCode) return (true, "OK");

            int status = (int)response.StatusCode;
            return (false, status switch
            {
                401 => "invalid key (401)",
                403 => "invalid key (403)",
                429 => "rate limited (429)",
                _ => $"HTTP {status}"
            });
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
}
