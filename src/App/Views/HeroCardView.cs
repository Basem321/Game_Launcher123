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
            Width = 540;
            Height = 520;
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

        public void UpdateGame(GameMediaInfo media)
        {
            if (media == null) return;

            if (!_isInitialized || _webView.CoreWebView2 == null)
            {
                _pendingMedia = media;
                return;
            }

            try
            {
                string posterUrl = media.PosterUrl ?? media.HeroUrl ?? "";
                if (!string.IsNullOrWhiteSpace(media.LocalHeroPath) && File.Exists(media.LocalHeroPath))
                    posterUrl = new Uri(Path.GetFullPath(media.LocalHeroPath)).AbsoluteUri;

                string logoUrl = media.LogoUrl ?? "";
                if (!string.IsNullOrWhiteSpace(media.LocalLogoPath) && File.Exists(media.LocalLogoPath))
                    logoUrl = new Uri(Path.GetFullPath(media.LocalLogoPath)).AbsoluteUri;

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
                    source = media.Source ?? ""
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

