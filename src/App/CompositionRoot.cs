#nullable enable
using System;
using System.Net.Http;
using System.Reflection;
using System.Threading;
using System.Windows;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Discovery;
using RadialLauncher.Infrastructure.Graphics;
using RadialLauncher.Infrastructure.Storage;
using RadialLauncher.Infrastructure.Windows;
using RadialLauncher.Media;
using RadialLauncher.Media.Sources;

namespace RadialLauncher.App;

/// <summary>
/// Composition root for Radial Launcher. Constructs, wires, and manages the lifecycle
/// of all application services and executes application startup without external DI containers.
/// </summary>
public sealed class CompositionRoot : IDisposable
{
    private static CompositionRoot? _current;
    public static CompositionRoot Current => _current ??= CreateDefault();

    public HttpClient HttpClient { get; }
    public IClock Clock { get; }
    public IAppPaths Paths { get; }
    public IOverrideRepository Overrides { get; }
    public ISteamIdResolver SteamIdResolver { get; }
    public MediaResolver MediaResolver { get; }
    public IgdbMediaService IgdbMediaService { get; }

    public CompositionRoot(
        HttpClient httpClient,
        IClock clock,
        IAppPaths paths,
        IOverrideRepository overrides,
        ISteamIdResolver steamIdResolver,
        MediaResolver mediaResolver,
        IgdbMediaService igdbMediaService)
    {
        HttpClient = httpClient;
        Clock = clock;
        Paths = paths;
        Overrides = overrides;
        SteamIdResolver = steamIdResolver;
        MediaResolver = mediaResolver;
        IgdbMediaService = igdbMediaService;
    }

    public static CompositionRoot CreateDefault()
    {
        var http = new HttpClient { Timeout = TimeSpan.FromSeconds(15) };
        var clock = SystemClock.Default;
        var paths = AppPaths.Default;
        var overrides = OverrideRepository.Default;
        var steamIdResolver = new SteamIdResolutionService();

        var steamSource = new SteamMediaSource(http);
        var proxySource = new ProxyMediaSource();
        var igdbMediaService = new IgdbMediaService(http, () => AppSettings.Current);
        var igdbSource = new IgdbMediaSource(igdbMediaService);
        var steamGridDbSource = new SteamGridDbSource();
        var wikiSource = new WikipediaMediaSource();
        var localSource = new LocalFallbackSource();

        var sources = new IMediaSource[]
        {
            steamSource,
            proxySource,
            igdbSource,
            steamGridDbSource,
            wikiSource,
            localSource
        };

        var mediaResolver = new MediaResolver(sources);
        return new CompositionRoot(http, clock, paths, overrides, steamIdResolver, mediaResolver, igdbMediaService);
    }

    public int Run(string[] args)
    {
        try
        {
            ParseArgs(args, out string? target, out bool demo, out bool install, out bool uninstall, out bool rescan, out bool generate, out bool mascotSpike, out bool mascotSpikeDisableWebGL);
            WebViewEnvironmentProvider.ConfigureSpike(mascotSpike && mascotSpikeDisableWebGL);

            if (install)
            {
                ShellIntegration.Install(ExePath());
                return 0;
            }
            if (uninstall)
            {
                ShellIntegration.Uninstall();
                return 0;
            }
            if (args.Length > 0 && (HasFlag(args, "-h") || HasFlag(args, "--help") || HasFlag(args, "/?")))
            {
                Config.MessageBox(Usage(), false);
                return 0;
            }
            if (args.Length > 0 && (HasFlag(args, "--version") || HasFlag(args, "-v")))
            {
                string version = typeof(CompositionRoot).Assembly
                    .GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion
                    ?? typeof(CompositionRoot).Assembly.GetName().Version?.ToString()
                    ?? "unknown";
                int metadataSeparator = version.IndexOf('+');
                if (metadataSeparator >= 0) version = version[..metadataSeparator];
                Config.MessageBox($"Radial Launcher v{version}", false);
                return 0;
            }

            if (generate)
            {
                GameDiscoveryService.Initialize(forceRescan: true, paths: Paths);
                GameDiscoveryService.RescanAsync(CancellationToken.None).GetAwaiter().GetResult();
                return 0;
            }

            if (HasFlag(args, "--media-report"))
            {
                MediaReportService.RunForLocalLibraryAsync(CancellationToken.None).GetAwaiter().GetResult();
                return 0;
            }

            // Initialize Game Discovery Service (scans all 10 providers in parallel)
            GameDiscoveryService.Initialize(rescan, Paths);

            GroupConfig group;
            if (demo || target == null)
            {
                group = Config.LoadGamesHub();
            }
            else
            {
                group = Config.Load(target);
                if (group == null || group.Items == null || group.Items.Count == 0)
                    group = Config.LoadGamesHub();
            }

            if (group.Items.Count == 0 && !GameDiscoveryService.IsFirstRun && !rescan)
            {
                Config.MessageBox("No launchable items found.", true);
                return 1;
            }

            var app = new Application();
            app.ShutdownMode = ShutdownMode.OnExplicitShutdown;
            bool hiddenTest = HasFlag(args, "--mascot-hidden-test");
            bool lifecycleTest = HasFlag(args, "--mascot-lifecycle-hidden-test");
            var window = new RadialWindow(group, mascotSpike, hiddenTest || lifecycleTest, lifecycleTest);
            window.Closed += async (s, e) =>
            {
                try { await window.MascotShutdownTask; }
                catch { }
                app.Shutdown();
            };
            app.Run(window);
            return 0;
        }
        catch (Exception ex)
        {
            Config.MessageBox(ex.Message + "\n\n" + ex.GetType().Name + ex.StackTrace, true);
            return 1;
        }
    }

    private static string ExePath()
    {
        try
        {
            return Environment.ProcessPath ?? AppContext.BaseDirectory;
        }
        catch { return "RadialLauncher.exe"; }
    }

    private static void ParseArgs(string[] args, out string? target, out bool demo,
        out bool install, out bool uninstall, out bool rescan, out bool generate,
        out bool mascotSpike, out bool mascotSpikeDisableWebGL)
    {
        target = null;
        demo = false;
        install = false;
        uninstall = false;
        rescan = false;
        generate = false;
        mascotSpike = false;
        mascotSpikeDisableWebGL = false;
        for (int i = 0; i < args.Length; i++)
        {
            string a = args[i];
            if (a.Equals("--open", StringComparison.OrdinalIgnoreCase))
            {
                if (i + 1 < args.Length) target = args[++i];
            }
            else if (a.Equals("--demo", StringComparison.OrdinalIgnoreCase)) demo = true;
            else if (a.Equals("--rescan", StringComparison.OrdinalIgnoreCase)) rescan = true;
            else if (a.Equals("--generate", StringComparison.OrdinalIgnoreCase)) generate = true;
            else if (a.Equals("--mascot-spike", StringComparison.OrdinalIgnoreCase)) mascotSpike = true;
            else if (a.Equals("--mascot-spike-disable-webgl", StringComparison.OrdinalIgnoreCase)) mascotSpikeDisableWebGL = true;
            else if (a.Equals("--install", StringComparison.OrdinalIgnoreCase)) install = true;
            else if (a.Equals("--uninstall", StringComparison.OrdinalIgnoreCase)) uninstall = true;
            else if (a.StartsWith("--", StringComparison.Ordinal) || a.StartsWith("/", StringComparison.Ordinal))
            {
                // unknown flag: ignore
            }
            else target = a;
        }
    }

    private static bool HasFlag(string[] args, string flag)
    {
        foreach (string a in args)
            if (a.Equals(flag, StringComparison.OrdinalIgnoreCase)) return true;
        return false;
    }

    private static string Usage()
    {
        return "Radial Launcher — a Fortnite-style radial game launcher.\n\n" +
            "Usage:\n" +
            "  RadialLauncher.exe                  open the game launcher\n" +
            "  RadialLauncher.exe <folder>         wheel for that folder's contents\n" +
            "  RadialLauncher.exe <group.json>     wheel from a config file\n" +
            "  RadialLauncher.exe --open <path>    open a folder or group config\n" +
            "  RadialLauncher.exe --demo          open the demo library\n" +
            "  RadialLauncher.exe --help          show this help\n" +
            "  RadialLauncher.exe --version       show the application version\n" +
            "  RadialLauncher.exe --rescan         rescan all 10 game providers\n" +
            "  RadialLauncher.exe --generate       run full game discovery scan and exit\n" +
            "  RadialLauncher.exe --media-report   resolve artwork and report non-Steam library titles\n" +
            "  RadialLauncher.exe --install        add \"Open Radial Menu\" to folder right-click\n" +
            "  RadialLauncher.exe --uninstall      remove the right-click entry\n\n" +
            "Developer mascot diagnostics (automated UI probes require both hidden flags):\n" +
            "  --mascot-hidden-test --mascot-offscreen-probe --mascot-stage-probe\n" +
            "  --mascot-hidden-test --mascot-offscreen-probe --mascot-stress-probe\n" +
            "  --mascot-hidden-test --mascot-offscreen-probe --mascot-ui-probe\n" +
            "  --mascot-debug enables diagnostics; --mascot-capture saves canvas snapshots.\n" +
            "  --mascot-spike shows the local 3D overlay; --mascot-spike-disable-webgl\n" +
            "  exercises renderer fallback when used together with --mascot-spike.\n\n" +
            "Controls: click a slice to launch · mouse wheel = pages · 1-9 = direct launch\n" +
            "Esc = back/close · C = chronological order · W = gaming wrapped.";
    }

    public void Dispose()
    {
        HttpClient.Dispose();
    }
}
