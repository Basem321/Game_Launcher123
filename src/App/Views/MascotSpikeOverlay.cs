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
    private const double WideViewportSize = 760;
    private const double WheelPadding = 64;
    private const string HostName = "mascot.local";
    private readonly Stopwatch _startup = Stopwatch.StartNew();
    private readonly string _profile = ReadProfile();
    private bool _disposed;
    private Stopwatch _navigation;
    private Task _shutdownTask;
    private readonly TaskCompletionSource<bool> _readySignal =
        new(TaskCreationOptions.RunContinuationsAsynchronously);

    internal event Action<JsonElement> MessageReceived;
    internal Task Ready => _readySignal.Task;
    internal bool IsReady => _readySignal.Task.IsCompletedSuccessfully && !_disposed;

    internal static bool DebugEnabled => Array.IndexOf(
        Environment.GetCommandLineArgs(), "--mascot-debug") >= 0;

    public MascotSpikeOverlay()
    {
        Width = 1;
        Height = 1;
        HorizontalAlignment = HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Top;
        IsHitTestVisible = false;
        Focusable = false;
        UseLayoutRounding = false;
        Background = Brushes.Transparent;
        DefaultBackgroundColor = System.Drawing.Color.FromArgb(0, 0, 0, 0);
        Loaded += InitializeAsync;
        GotKeyboardFocus += (sender, args) =>
        {
            if (DebugEnabled) Record("input: overlay-got-keyboard-focus");
        };
        Record($"phase=control-created elapsedMs={_startup.Elapsed.TotalMilliseconds:F0} profile={_profile}");
    }

    public bool DebugEnabledForInput => DebugEnabled;

    internal async Task PostMessageAsync(object message)
    {
        string json = JsonSerializer.Serialize(message);
        await Dispatcher.InvokeAsync(() =>
        {
            if (_disposed) throw new ObjectDisposedException(nameof(MascotSpikeOverlay));
            if (CoreWebView2 == null) throw new InvalidOperationException("WebView2 is not initialized.");
            CoreWebView2.PostWebMessageAsJson(json);
        }).Task;
    }

    public void Position(Point wheelCenter, double wheelRadius, Rect buttonBounds)
    {
        double left;
        double top;
        if (_profile is "baseline" or "wide-overlay")
        {
            left = wheelCenter.X - WideViewportSize / 2;
            top = wheelCenter.Y - WideViewportSize / 2;
            Width = Height = WideViewportSize;
        }
        else
        {
            left = wheelCenter.X - wheelRadius - WheelPadding;
            top = wheelCenter.Y - wheelRadius - WheelPadding;
            double characterHeight = wheelRadius * 0.82 * 0.48;
            double right = Math.Max(wheelCenter.X + wheelRadius + WheelPadding,
                buttonBounds.Right + WheelPadding);
            double bottom = Math.Max(wheelCenter.Y + wheelRadius + WheelPadding,
                buttonBounds.Bottom + characterHeight * 0.5 + 24);
            Width = Math.Max(360, right - left);
            Height = Math.Max(360, bottom - top);
        }
        Margin = new Thickness(left, top, 0, 0);
        Record($"phase=viewport widthDip={Width:F0} heightDip={Height:F0} wheelRadiusDip={wheelRadius:F0} profile={_profile}");
    }

    private async void InitializeAsync(object sender, RoutedEventArgs e)
    {
        Loaded -= InitializeAsync;
        try
        {
            var environmentWatch = Stopwatch.StartNew();
            var environment = await WebViewEnvironmentProvider.GetAsync();
            Record($"phase=environment-ready elapsedMs={environmentWatch.Elapsed.TotalMilliseconds:F0}");
            WebViewEnvironmentProvider.RecordConsumer("mascot", environment);
            if (_disposed) return;

            var ensureWatch = Stopwatch.StartNew();
            await EnsureCoreWebView2Async(environment);
            Record($"phase=ensure-core-complete elapsedMs={ensureWatch.Elapsed.TotalMilliseconds:F0}");
            if (_disposed) return;

            var core = CoreWebView2;
            core.Settings.AreDevToolsEnabled = false;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.Settings.IsStatusBarEnabled = false;
            core.Settings.IsZoomControlEnabled = false;
            core.Settings.AreBrowserAcceleratorKeysEnabled = false;
            core.NavigationStarting += OnNavigationStarting;
            core.NavigationCompleted += OnNavigationCompleted;
            core.WebMessageReceived += OnWebMessageReceived;

            string folder = Path.Combine(AppContext.BaseDirectory, "assets", "web", "mascot");
            if (!Directory.Exists(folder))
                folder = Path.GetFullPath("assets/web/mascot");
            core.SetVirtualHostNameToFolderMapping(
                HostName, folder, CoreWebView2HostResourceAccessKind.Allow);
            string query = $"?debug={(DebugEnabled ? 1 : 0)}&profile={Uri.EscapeDataString(_profile)}";
            if (Array.IndexOf(Environment.GetCommandLineArgs(), "--mascot-capture") >= 0)
                query += "&capture=1";
            _navigation = Stopwatch.StartNew();
            core.Navigate($"https://{HostName}/mascot.html{query}");
            Record("phase=navigate-requested");
        }
        catch (Exception ex)
        {
            Record($"init-error: {ex.GetType().Name}: {ex.Message}");
            _readySignal.TrySetException(ex);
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
            _readySignal.TrySetException(new InvalidOperationException(
                $"Mascot navigation failed: {e.WebErrorStatus}"));
            Visibility = Visibility.Collapsed;
        }
        else
        {
            Record($"phase=navigation-complete elapsedMs={_navigation?.Elapsed.TotalMilliseconds ?? 0:F0}");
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
                _readySignal.TrySetResult(true);
                Record($"phase=js-ready elapsedMs={_startup.Elapsed.TotalMilliseconds:F0} moduleCount={ReadNumber(root, "moduleCount"):F0} moduleWallMs={ReadNumber(root, "moduleWallMs"):F1} rendererMs={ReadNumber(root, "rendererMs"):F1} modelMs={ReadNumber(root, "modelMs"):F1} fpsCap={ReadNumber(root, "fpsCap"):F0} pixelRatioCap={ReadNumber(root, "pixelRatioCap"):F1} antialias={ReadBoolean(root, "antialias")} documentHidden={ReadBoolean(root, "documentHidden")} profile={_profile}");
            }
            else if (type == "mascot.phase")
            {
                string name = root.TryGetProperty("name", out var value) ? value.GetString() ?? "unknown" : "unknown";
                if (name == "setup")
                    Record($"phase=setup width={ReadNumber(root, "width"):F0} height={ReadNumber(root, "height"):F0} dpr={ReadNumber(root, "dpr"):F1} pixelRatio={ReadNumber(root, "pixelRatio"):F1} wheel=({ReadNestedNumber(root, "wheel", "cx"):F0},{ReadNestedNumber(root, "wheel", "cy"):F0}) button=({ReadNestedNumber(root, "button", "x"):F0},{ReadNestedNumber(root, "button", "y"):F0},{ReadNestedNumber(root, "button", "w"):F0},{ReadNestedNumber(root, "button", "h"):F0})");
                else
                    Record($"phase={name} elapsedMs={ReadNumber(root, "elapsedMs"):F1}");
            }
            else if (type == "mascot.first-frame")
                Record($"phase=first-frame elapsedMs={ReadNumber(root, "elapsedMs"):F1}");
            else if (type == "mascot.metrics")
            {
                Record($"metrics: fps={ReadNumber(root, "fps"):F1}, triangles={ReadNumber(root, "triangles"):F0}");
            }
            else if (type == "mascot.disposed")
                Record("phase=js-disposed");
            else if (type == "mascot.snapshot")
                SaveSnapshot(root);
            else if (type == "mascot.error")
            {
                string message = root.TryGetProperty("message", out var value)
                    ? value.GetString() ?? "unknown"
                    : "unknown";
                Record($"webgl-error: {message}");
                _readySignal.TrySetException(new InvalidOperationException(message));
                Visibility = Visibility.Collapsed;
            }
            MessageReceived?.Invoke(root.Clone());
        }
        catch (Exception ex)
        {
            Record($"message-error: {ex.GetType().Name}");
        }
    }

    private static void SaveSnapshot(JsonElement root)
    {
        string name = root.TryGetProperty("name", out JsonElement nameValue) && nameValue.ValueKind == JsonValueKind.String
            ? nameValue.GetString() ?? ""
            : "";
        if (name is not ("enter" or "push" or "wait" or "react" or "exit")) return;
        if (!root.TryGetProperty("dataUrl", out JsonElement dataValue) || dataValue.ValueKind != JsonValueKind.String) return;
        string dataUrl = dataValue.GetString() ?? "";
        const string prefix = "data:image/png;base64,";
        if (!dataUrl.StartsWith(prefix, StringComparison.Ordinal)) return;
        try
        {
            byte[] png = Convert.FromBase64String(dataUrl.Substring(prefix.Length));
            string path = Path.Combine(Path.GetTempPath(), $"RadialLauncher-mascot-{name}.png");
            File.WriteAllBytes(path, png);
            Record($"snapshot={name} bytes={png.Length}");
        }
        catch (Exception ex)
        {
            Record($"snapshot-error name={name} error={ex.GetType().Name}");
        }
    }

    private static double ReadNumber(JsonElement root, string name)
    {
        return root.TryGetProperty(name, out var value) && value.TryGetDouble(out double number)
            ? number
            : 0;
    }

    private static double ReadNestedNumber(JsonElement root, string parent, string name) =>
        root.TryGetProperty(parent, out JsonElement nested) ? ReadNumber(nested, name) : 0;

    private static string ReadProfile()
    {
        const string prefix = "--mascot-profile=";
        foreach (string argument in Environment.GetCommandLineArgs())
        {
            if (!argument.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) continue;
            string profile = argument.Substring(prefix.Length).ToLowerInvariant();
            return profile is "baseline" or "no-fps-cap" or "no-dpr-cap" or "antialias-on" or "wide-overlay"
                ? profile
                : "default";
        }
        return "default";
    }

    private static bool ReadBoolean(JsonElement root, string name) =>
        root.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.True;

    internal static void Record(string message)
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

    public Task ShutdownAsync() => _shutdownTask ??= ShutdownCoreAsync();

    private async Task ShutdownCoreAsync()
    {
        if (_disposed) return;
        _disposed = true;
        Record("phase=dispose-requested");
        _readySignal.TrySetException(new ObjectDisposedException(nameof(MascotSpikeOverlay)));
        try
        {
            var core = CoreWebView2;
            if (core != null)
            {
                var disposeWatch = Stopwatch.StartNew();
                try { core.PostWebMessageAsJson("{\"type\":\"mascot.dispose\"}"); }
                catch { }
                await core.ExecuteScriptAsync("window.mascotDispose?.()").WaitAsync(TimeSpan.FromSeconds(5));
                Record($"phase=js-dispose-complete elapsedMs={disposeWatch.Elapsed.TotalMilliseconds:F0}");
            }
        }
        catch (Exception ex)
        {
            Record($"phase=js-dispose-unavailable error={ex.GetType().Name}");
        }
        try { base.Dispose(); }
        catch { }
        Record("phase=control-disposed");
    }
}
