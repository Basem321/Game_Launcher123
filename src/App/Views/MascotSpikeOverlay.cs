using System;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Windows;
using System.Windows.Media;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

namespace RadialLauncher;

internal sealed class MascotSpikeOverlay : WebView2CompositionControl
{
    private const double ViewportSize = 760;
    private const string HostName = "mascot.local";
    private readonly Stopwatch _startup = Stopwatch.StartNew();
    private bool _disposed;

    public MascotSpikeOverlay()
    {
        Width = ViewportSize;
        Height = ViewportSize;
        HorizontalAlignment = HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Top;
        IsHitTestVisible = false;
        Focusable = false;
        UseLayoutRounding = false;
        Background = Brushes.Transparent;
        DefaultBackgroundColor = System.Drawing.Color.FromArgb(0, 0, 0, 0);
        Loaded += InitializeAsync;
    }

    public void Position(Point wheelCenter)
    {
        Margin = new Thickness(
            wheelCenter.X - ViewportSize / 2,
            wheelCenter.Y - ViewportSize / 2,
            0,
            0);
    }

    private async void InitializeAsync(object sender, RoutedEventArgs e)
    {
        Loaded -= InitializeAsync;
        try
        {
            var environment = await WebViewEnvironmentProvider.GetAsync();
            if (_disposed) return;

            await EnsureCoreWebView2Async(environment);
            if (_disposed) return;

            var core = CoreWebView2;
            core.Settings.AreDevToolsEnabled = false;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.Settings.IsStatusBarEnabled = false;
            core.Settings.IsZoomControlEnabled = false;
            core.NavigationStarting += OnNavigationStarting;
            core.NavigationCompleted += OnNavigationCompleted;
            core.WebMessageReceived += OnWebMessageReceived;

            string folder = Path.Combine(AppContext.BaseDirectory, "assets", "web", "mascot");
            if (!Directory.Exists(folder))
                folder = Path.GetFullPath("assets/web/mascot");
            core.SetVirtualHostNameToFolderMapping(
                HostName, folder, CoreWebView2HostResourceAccessKind.Allow);
            core.Navigate($"https://{HostName}/mascot.html");
        }
        catch (Exception ex)
        {
            Record($"init-error: {ex.GetType().Name}: {ex.Message}");
            Visibility = Visibility.Collapsed;
        }
    }

    private void OnNavigationStarting(object sender, CoreWebView2NavigationStartingEventArgs e)
    {
        try
        {
            if (!string.Equals(new Uri(e.Uri).Host, HostName, StringComparison.OrdinalIgnoreCase))
            {
                e.Cancel = true;
                Record("blocked-navigation");
            }
        }
        catch
        {
            e.Cancel = true;
            Record("invalid-navigation");
        }
    }

    private void OnNavigationCompleted(object sender, CoreWebView2NavigationCompletedEventArgs e)
    {
        if (!e.IsSuccess)
        {
            Record($"navigation-error: {e.WebErrorStatus}");
            Visibility = Visibility.Collapsed;
        }
    }

    private void OnWebMessageReceived(object sender, CoreWebView2WebMessageReceivedEventArgs e)
    {
        try
        {
            using var document = JsonDocument.Parse(e.WebMessageAsJson);
            var root = document.RootElement;
            string type = root.TryGetProperty("type", out var typeValue)
                ? typeValue.GetString() ?? ""
                : "";

            if (type == "mascot.ready")
            {
                double loadMs = ReadNumber(root, "loadMs");
                Record($"ready: elapsedMs={_startup.Elapsed.TotalMilliseconds:F0}, modelMs={loadMs:F0}");
            }
            else if (type == "mascot.metrics")
            {
                Record($"metrics: fps={ReadNumber(root, "fps"):F1}, triangles={ReadNumber(root, "triangles"):F0}");
            }
            else if (type == "mascot.error")
            {
                string message = root.TryGetProperty("message", out var value)
                    ? value.GetString() ?? "unknown"
                    : "unknown";
                Record($"webgl-error: {message}");
                Visibility = Visibility.Collapsed;
            }
        }
        catch (Exception ex)
        {
            Record($"message-error: {ex.GetType().Name}");
        }
    }

    private static double ReadNumber(JsonElement root, string name)
    {
        return root.TryGetProperty(name, out var value) && value.TryGetDouble(out double number)
            ? number
            : 0;
    }

    private static void Record(string message)
    {
        string line = $"{DateTime.UtcNow:O} {message}{Environment.NewLine}";
        Debug.Write(line);
        try
        {
            File.AppendAllText(
                Path.Combine(Path.GetTempPath(), "RadialLauncher-mascot-spike.log"), line);
        }
        catch { }
    }

    public void Shutdown()
    {
        _disposed = true;
        try { base.Dispose(); }
        catch { }
    }
}
