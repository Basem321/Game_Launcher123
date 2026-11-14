using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher
{
    public class GameMediaInfo
    {
        public string Title { get; set; }
        public string AppId { get; set; }
        public string IgdbGameId { get; set; }
        public string Genre { get; set; }
        public string Description { get; set; }
        public string HeroUrl { get; set; }      // 1920x620 wide cinematic art (online URL)
        public string LogoUrl { get; set; }      // transparent logo png (online URL)
        public string CoverUrl { get; set; }     // vertical 600x900 cover (online URL)
        public string VideoUrl { get; set; }     // HLS m3u8 or MP4 streaming URL or YouTube id (never saved to disk)
        public string VideoType { get; set; }    // "hls" | "mp4" | "youtube"
        public List<string> VideoIds { get; set; } = new List<string>(); // alternate videos (YouTube ids) tried when the first fails
        public string Source { get; set; }       // "Steam" | "IGDB" | "Local"
        public string PosterUrl { get; set; }    // Poster / header image URL
        public string LocalLogoPath { get; set; }
        public string LocalHeroPath { get; set; }
        public DateTime CachedAt { get; set; }
        public int LookupVersion { get; set; }
        public List<GameMediaImageCandidate> BackgroundCandidates { get; set; } = new List<GameMediaImageCandidate>();
        public List<SteamMediaAlternative> AlternativeSteamMatches { get; set; } = new List<SteamMediaAlternative>();
        public string ImageSource { get; set; }
        public string VideoSource { get; set; }
        public string SteamGridDbGameId { get; set; }
        public string DominantColor { get; set; } = "#191624";
        public bool IsPanoramicBackground { get; set; }
        public string SteamLookupResult { get; set; }
        public string IgdbLookupResult { get; set; }
        public string SteamGridDbLookupResult { get; set; }
    }

    public class GameMediaImageCandidate
    {
        public string Url { get; set; }
        public string Source { get; set; }
        public bool IsPanoramicFallback { get; set; }
        public int Width { get; set; }
        public int Height { get; set; }
        public double Score { get; set; }
    }

    public class SteamMediaAlternative
    {
        public string AppId { get; set; }
        public string Name { get; set; }
        public double Similarity { get; set; }
    }

    public static class SteamMediaService
    {
        private static readonly HttpClient _http = new HttpClient();

        public static readonly string CacheDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "RadialLauncher", "Cache");
            
        public static readonly string ImagesDir = Path.Combine(CacheDir, "images");
        private static readonly string CacheFile = Path.Combine(CacheDir, "cache.json");
        
        internal static readonly ConcurrentDictionary<string, GameMediaInfo> _cache = 
            new ConcurrentDictionary<string, GameMediaInfo>(StringComparer.OrdinalIgnoreCase);
            
        internal static readonly TimeSpan CacheTtl = TimeSpan.FromDays(30);
        internal const int CurrentLookupVersion = 6;
        private const long MaxSingleFileBytes = 20 * 1024 * 1024; // 20 MB per-file cap (no total limit)

        // Dynamic title -> Steam AppID cache (no hardcoded games)
        public static readonly ConcurrentDictionary<string, string> AppIdCache = 
            new ConcurrentDictionary<string, string>(StringComparer.OrdinalIgnoreCase);

        public static void RegisterAppId(string title, string appId)
        {
            if (!string.IsNullOrEmpty(title) && !string.IsNullOrEmpty(appId))
            {
                AppIdCache[CleanGameTitle(title)] = appId;
            }
        }

        public static List<Discovery.SteamSearchResult> GetAlternativeMatches(string title)
        {
            string key = CleanGameTitle(title);
            if (!_cache.TryGetValue(key, out var media) || media.AlternativeSteamMatches == null)
                return new List<Discovery.SteamSearchResult>();
            return media.AlternativeSteamMatches.Select(match => new Discovery.SteamSearchResult(
                match.AppId,
                match.Name,
                $"https://cdn.akamai.steamstatic.com/steam/apps/{match.AppId}/header.jpg"))
                .ToList();
        }

        private static readonly HashSet<string> ReservedDeviceNames = new(StringComparer.OrdinalIgnoreCase)
        {
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4",
            "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
            "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"
        };

        public static string SanitizeFileName(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return "img_" + Guid.NewGuid().ToString("N");
            var invalid = Path.GetInvalidFileNameChars();
            var sb = new System.Text.StringBuilder(raw.Length);
            foreach (var c in raw)
            {
                if (Array.IndexOf(invalid, c) >= 0 || c == '"' || c == '<' || c == '>' || c == '|' || c == ':' || c == '*' || c == '?' || c == '\\' || c == '/')
                    sb.Append('_');
                else
                    sb.Append(c);
            }
            string cleaned = sb.ToString().Trim(' ', '.');
            if (string.IsNullOrEmpty(cleaned) || ReservedDeviceNames.Contains(cleaned))
                cleaned = "_" + cleaned;
            return cleaned;
        }

        static SteamMediaService()
        {
            try
            {
                if (!Directory.Exists(CacheDir))
                    Directory.CreateDirectory(CacheDir);
                if (!Directory.Exists(ImagesDir))
                    Directory.CreateDirectory(ImagesDir);

                _http.Timeout = TimeSpan.FromSeconds(8);
                _http.DefaultRequestHeaders.Add("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)");

                LoadDiskCache();

                Task.Run(() =>
                {
                    try { CleanupOrphanedCache(); } catch { }
                });
            }
            catch { }
        }

        private static void LoadDiskCache()
        {
            try
            {
                if (File.Exists(CacheFile))
                {
                    string json = File.ReadAllText(CacheFile);
                    var list = JsonSerializer.Deserialize<Dictionary<string, GameMediaInfo>>(json);
                    if (list != null)
                    {
                        foreach (var kvp in list)
                        {
                            if (DateTime.UtcNow - kvp.Value.CachedAt < CacheTtl)
                            {
                                _cache[kvp.Key] = kvp.Value;
                            }
                        }
                    }
                }
            }
            catch { }
        }

        public static void SaveDiskCache()
        {
            try
            {
                if (!Directory.Exists(CacheDir))
                    Directory.CreateDirectory(CacheDir);

                string json = JsonSerializer.Serialize(_cache, new JsonSerializerOptions { WriteIndented = true });
                File.WriteAllText(CacheFile, json);
            }
            catch { }
        }

        public static void InvalidateMediaCache()
        {
            _cache.Clear();
            try { if (File.Exists(CacheFile)) File.Delete(CacheFile); } catch { }
        }

        /// <summary>
        /// Cleanup cache by age and total size (caps image cache to 300MB, pruning oldest first).
        /// </summary>
        public static void CleanupOrphanedCache()
        {
            try
            {
                if (!Directory.Exists(ImagesDir)) return;
                var dirInfo = new DirectoryInfo(ImagesDir);
                var files = dirInfo.GetFiles();

                long totalBytes = 0;
                var fileList = new List<FileInfo>();
                var cutoff = DateTime.UtcNow.Subtract(CacheTtl);

                foreach (var f in files)
                {
                    try
                    {
                        if (f.LastWriteTimeUtc < cutoff)
                        {
                            f.Delete();
                            continue;
                        }
                        totalBytes += f.Length;
                        fileList.Add(f);
                    }
                    catch { }
                }

                const long maxTotalBytes = 300L * 1024 * 1024; // 300 MB
                const long targetBytes = 200L * 1024 * 1024;   // Prune to 200 MB

                if (totalBytes > maxTotalBytes)
                {
                    var sorted = fileList.OrderBy(f => f.LastWriteTimeUtc).ToList();
                    foreach (var f in sorted)
                    {
                        try
                        {
                            long len = f.Length;
                            f.Delete();
                            totalBytes -= len;
                            if (totalBytes <= targetBytes) break;
                        }
                        catch { }
                    }
                }
            }
            catch { }
        }

        /// <summary>
        /// Caches a small image (logo or hero wallpaper) on disk up to the 20MB limit using streaming.
        /// Never buffers oversized files into memory.
        /// </summary>
        public static async Task<string> DownloadAndCacheImageAsync(
            string url, string cacheFileName, CancellationToken ct = default)
        {
            if (string.IsNullOrEmpty(url) || string.IsNullOrEmpty(cacheFileName)) return null;

            string safeFileName = SanitizeFileName(cacheFileName);
            string localPath = Path.Combine(ImagesDir, safeFileName);
            if (File.Exists(localPath)) return localPath;

            string tempPath = localPath + ".tmp." + Guid.NewGuid().ToString("N");
            try
            {
                using var req = new HttpRequestMessage(HttpMethod.Get, url);
                using var res = await _http.SendAsync(req, HttpCompletionOption.ResponseHeadersRead, ct);
                if (!res.IsSuccessStatusCode) return null;

                if (res.Content.Headers.ContentLength.HasValue && res.Content.Headers.ContentLength.Value > MaxSingleFileBytes)
                    return null;

                using (var netStream = await res.Content.ReadAsStreamAsync(ct))
                using (var fileStream = new FileStream(tempPath, FileMode.Create, FileAccess.Write, FileShare.None))
                {
                    byte[] buffer = new byte[8192];
                    long totalRead = 0;
                    int read;
                    while ((read = await netStream.ReadAsync(buffer, 0, buffer.Length, ct)) > 0)
                    {
                        totalRead += read;
                        if (totalRead > MaxSingleFileBytes)
                        {
                            fileStream.Close();
                            try { File.Delete(tempPath); } catch { }
                            return null;
                        }
                        await fileStream.WriteAsync(buffer, 0, read, ct);
                    }
                }

                if (File.Exists(localPath)) File.Delete(localPath);
                File.Move(tempPath, localPath);
                return localPath;
            }
            catch
            {
                try { if (File.Exists(tempPath)) File.Delete(tempPath); } catch { }
                return null;
            }
        }

        public static Task<GameMediaInfo> GetGameMediaAsync(
            string gameTitle, CancellationToken ct, string steamAppId = null, string localIconPath = null,
            string uniqueId = null)
        {
            return GameMediaResolver.ResolveAsync(gameTitle, ct, steamAppId, localIconPath, uniqueId);
        }
        public static string CleanGameTitle(string s)
        {
            if (string.IsNullOrEmpty(s)) return "";
            string t = s.Replace("™", "").Replace("®", "").Replace("©", "");
            string[] cleanup = { "Remastered", "Definitive Edition", "Game of the Year Edition", "GOTY" };
            foreach (var c in cleanup)
                t = t.Replace(c, "", StringComparison.OrdinalIgnoreCase);
            return t.Trim();
        }
    }
}
