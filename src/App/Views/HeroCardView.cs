using System;
using System.IO;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

namespace RadialLauncher
{
    public class HeroCardView : UserControl
    {
        private WebView2 _webView;
        private bool _isInitialized;
        private GameMediaInfo _pendingMedia;

        public HeroCardView()
        {
            Background = System.Windows.Media.Brushes.Transparent;
            Width = 560;
            Height = 640;
            HorizontalAlignment = HorizontalAlignment.Center;
            VerticalAlignment = VerticalAlignment.Center;

            _webView = new WebView2
            {
                DefaultBackgroundColor = System.Drawing.Color.Transparent
            };

            Content = _webView;
            Loaded += OnLoaded;
        }

        private async void OnLoaded(object sender, RoutedEventArgs e)
        {
            Loaded -= OnLoaded;
            await InitWebViewAsync();
        }

        private async Task InitWebViewAsync()
        {
            try
            {
                string userDataDir = Path.Combine(
                    Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                    "RadialLauncher", "WebView2");

                if (!Directory.Exists(userDataDir))
                    Directory.CreateDirectory(userDataDir);

                var options = new CoreWebView2EnvironmentOptions(
                    "--disable-features=TranslateUI,OptimizationHints --disable-background-timer-throttling " +
                    "--autoplay-policy=no-user-gesture-required");
                var env = await CoreWebView2Environment.CreateAsync(null, userDataDir, options);
                await _webView.EnsureCoreWebView2Async(env);

                _webView.CoreWebView2.Settings.AreDefaultContextMenusEnabled = false;
                _webView.CoreWebView2.Settings.AreDevToolsEnabled = false;
                _webView.CoreWebView2.Settings.IsZoomControlEnabled = false;
                _webView.CoreWebView2.Settings.IsStatusBarEnabled = false;
                _webView.CoreWebView2.Settings.AreBrowserAcceleratorKeysEnabled = false;

                // hero.html reports fullscreen / playback state; used to mute wheel sounds
                _webView.CoreWebView2.WebMessageReceived += OnWebMessage;

                string webFolder = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "assets", "web");
                if (!Directory.Exists(webFolder))
                {
                    // Fallback to relative path if running from bin
                    webFolder = Path.GetFullPath("assets/web");
                }

                _webView.CoreWebView2.SetVirtualHostNameToFolderMapping(
                    "hero.local",
                    webFolder,
                    CoreWebView2HostResourceAccessKind.Allow);

                _webView.CoreWebView2.AddWebResourceRequestedFilter(
                    "https://localfile.local/*",
                    CoreWebView2WebResourceContext.All);

                _webView.CoreWebView2.WebResourceRequested += OnWebResourceRequested;

                _webView.CoreWebView2.Navigate("https://hero.local/hero.html");

                _webView.NavigationCompleted += (s, args) =>
                {
                    _isInitialized = true;
                    if (_pendingMedia != null)
                    {
                        UpdateGame(_pendingMedia);
                        _pendingMedia = null;
                    }
                };
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine("WebView2 Init Error: " + ex.Message);
            }
        }

        public void UpdateGame(GameMediaInfo media, string accent = null, string playtime = null)
        {
            if (media == null) return;

            if (!_isInitialized || _webView.CoreWebView2 == null)
            {
                _pendingMedia = media;
                return;
            }

            try
            {
                string rawPoster = !string.IsNullOrWhiteSpace(media.LocalHeroPath) && File.Exists(media.LocalHeroPath)
                    ? media.LocalHeroPath
                    : (media.PosterUrl ?? media.HeroUrl ?? "");
                string posterUrl = ToWebUrl(rawPoster);

                string rawLogo = !string.IsNullOrWhiteSpace(media.LocalLogoPath) && File.Exists(media.LocalLogoPath)
                    ? media.LocalLogoPath
                    : (media.LogoUrl ?? "");
                string logoUrl = ToWebUrl(rawLogo);

                var videoIds = media.VideoIds ?? new System.Collections.Generic.List<string>();
                if (videoIds.Count == 0 && !string.IsNullOrWhiteSpace(media.VideoUrl) &&
                    string.Equals(media.VideoType, "youtube", StringComparison.OrdinalIgnoreCase))
                {
                    videoIds = new System.Collections.Generic.List<string> { media.VideoUrl };
                }

                var payload = new
                {
                    title = media.Title ?? "",
                    genre = media.Genre ?? "Game",
                    desc = media.Description ?? "",
                    posterUrl,
                    logoUrl,
                    videoUrl = media.VideoUrl ?? "",
                    videoType = media.VideoType ?? "",
                    videoIds,
                    source = media.Source ?? "",
                    accent = accent ?? media.DominantColor ?? "#A855F7",
                    playtime = playtime ?? ""
                };

                string json = JsonSerializer.Serialize(payload);
                _webView.CoreWebView2.ExecuteScriptAsync($"window.updateHero({json})");
            }
            catch { }
        }

        public void StopVideo()
        {
            try
            {
                if (_isInitialized && _webView.CoreWebView2 != null)
                {
                    _webView.CoreWebView2.ExecuteScriptAsync("window.stopVideo()");
                }
            }
            catch { }
        }

        private void OnWebResourceRequested(object sender, CoreWebView2WebResourceRequestedEventArgs e)
        {
            try
            {
                var uri = new Uri(e.Request.Uri);
                if (string.Equals(uri.Host, "localfile.local", StringComparison.OrdinalIgnoreCase))
                {
                    string query = uri.Query;
                    string filePath = "";
                    if (query.StartsWith("?path=", StringComparison.OrdinalIgnoreCase))
                    {
                        filePath = Uri.UnescapeDataString(query.Substring(6));
                    }
                    if (!string.IsNullOrEmpty(filePath) && File.Exists(filePath))
                    {
                        var stream = File.OpenRead(filePath);
                        string ext = Path.GetExtension(filePath).ToLowerInvariant();
                        string mime = ext switch
                        {
                            ".png" => "image/png",
                            ".jpg" or ".jpeg" => "image/jpeg",
                            ".webp" => "image/webp",
                            ".gif" => "image/gif",
                            ".svg" => "image/svg+xml",
                            _ => "application/octet-stream"
                        };
                        e.Response = _webView.CoreWebView2.Environment.CreateWebResourceResponse(
                            stream, 200, "OK", $"Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *");
                        return;
                    }
                }
            }
            catch { }

            try
            {
                e.Response = _webView.CoreWebView2.Environment.CreateWebResourceResponse(
                    null, 404, "Not Found", "Access-Control-Allow-Origin: *");
            }
            catch { }
        }

        private static string ToWebUrl(string pathOrUrl)
        {
            if (string.IsNullOrWhiteSpace(pathOrUrl)) return "";
            if (pathOrUrl.StartsWith("http://", StringComparison.OrdinalIgnoreCase) ||
                pathOrUrl.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            {
                return pathOrUrl;
            }
            if (pathOrUrl.StartsWith("file://", StringComparison.OrdinalIgnoreCase))
            {
                try
                {
                    var uri = new Uri(pathOrUrl);
                    string local = uri.LocalPath;
                    if (File.Exists(local))
                        return $"https://localfile.local/?path={Uri.EscapeDataString(local)}";
                }
                catch { }
            }
            if (File.Exists(pathOrUrl))
            {
                return $"https://localfile.local/?path={Uri.EscapeDataString(Path.GetFullPath(pathOrUrl))}";
            }
            return pathOrUrl;
        }

        /// <summary>hero.html posts {type:"fullscreen", value:true/false} whenever the
        /// trailer enters or leaves fullscreen; wheel UI sounds are muted meanwhile.</summary>
        private void OnWebMessage(object sender, CoreWebView2WebMessageReceivedEventArgs e)
        {
            try
            {
                using var doc = System.Text.Json.JsonDocument.Parse(e.WebMessageAsJson);
                var root = doc.RootElement;
                if (root.TryGetProperty("type", out var type) && type.ValueKind == System.Text.Json.JsonValueKind.String)
                {
                    string kind = type.GetString() ?? "";
                    if (kind == "fullscreen" &&
                        root.TryGetProperty("value", out var val) &&
                        (val.ValueKind == System.Text.Json.JsonValueKind.True ||
                         val.ValueKind == System.Text.Json.JsonValueKind.False))
                    {
                        SoundService.SetVideoFullscreen(val.GetBoolean());
                    }
                }
            }
            catch { }
        }
    }
}

