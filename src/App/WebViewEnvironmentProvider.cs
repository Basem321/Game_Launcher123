using System;
using System.IO;
using System.Threading.Tasks;
using Microsoft.Web.WebView2.Core;

namespace RadialLauncher;

internal static class WebViewEnvironmentProvider
{
    private static readonly object Sync = new();
    private static Task<CoreWebView2Environment> _environmentTask;
    private static bool _disableWebGLForSpike;

    public static void ConfigureSpike(bool disableWebGL)
    {
        if (!disableWebGL) return;
        lock (Sync)
        {
            if (_environmentTask != null)
                throw new InvalidOperationException("WebView2 is already initialized.");
            _disableWebGLForSpike = true;
        }
    }

    public static Task<CoreWebView2Environment> GetAsync()
    {
        lock (Sync)
            return _environmentTask ??= CreateAsync();
    }

    private static async Task<CoreWebView2Environment> CreateAsync()
    {
        string userDataFolder = Path.Combine(
            _disableWebGLForSpike
                ? Path.Combine(Path.GetTempPath(), $"RadialLauncher-mascot-spike-{Environment.ProcessId}")
                : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher"),
            "WebView2");
        Directory.CreateDirectory(userDataFolder);

        string browserArguments =
            "--disable-features=TranslateUI,OptimizationHints --disable-background-timer-throttling " +
            "--autoplay-policy=no-user-gesture-required" +
            (_disableWebGLForSpike ? " --disable-webgl" : "");
        var options = new CoreWebView2EnvironmentOptions(browserArguments);
        return await CoreWebView2Environment.CreateAsync(null, userDataFolder, options)
            .ConfigureAwait(false);
    }
}
