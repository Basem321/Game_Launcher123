using System;
using System.IO;
using System.Runtime.CompilerServices;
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

    public static void RecordConsumer(string consumer, CoreWebView2Environment environment)
    {
        if (!MascotSpikeOverlay.DebugEnabled) return;
        lock (Sync)
        {
            bool sameEnvironment = _environmentTask?.IsCompletedSuccessfully == true &&
                ReferenceEquals(_environmentTask.Result, environment);
            string folder = _disableWebGLForSpike
                ? "temporary diagnostic WebView2 profile"
                : "%APPDATA%\\RadialLauncher\\WebView2";
            MascotSpikeOverlay.Record(
                $"environment consumer={consumer} shared={sameEnvironment} id={RuntimeHelpers.GetHashCode(environment)} folder={folder}");
        }
    }

    private static async Task<CoreWebView2Environment> CreateAsync()
    {
        string userDataFolder = Path.Combine(
            _disableWebGLForSpike
                ? Path.Combine(RadialLauncher.Infrastructure.Storage.AppPaths.ResolveAppDataDir(), "WebView2Spike", $"pid-{Environment.ProcessId}")
                : RadialLauncher.Infrastructure.Storage.AppPaths.ResolveAppDataDir(),
            "WebView2");
        Directory.CreateDirectory(userDataFolder);

        string browserArguments =
            "--disable-features=TranslateUI,OptimizationHints --disable-background-timer-throttling " +
            "--autoplay-policy=no-user-gesture-required" +
            (_disableWebGLForSpike ? " --disable-webgl" : "");
        if (Array.IndexOf(Environment.GetCommandLineArgs(), "--mascot-stage-probe") >= 0 ||
            Array.IndexOf(Environment.GetCommandLineArgs(), "--mascot-stress-probe") >= 0)
        {
            browserArguments += " --disable-backgrounding-occluded-windows --disable-renderer-backgrounding";
        }
        var options = new CoreWebView2EnvironmentOptions(browserArguments);
        return await CoreWebView2Environment.CreateAsync(null, userDataFolder, options)
            .ConfigureAwait(false);
    }
}
