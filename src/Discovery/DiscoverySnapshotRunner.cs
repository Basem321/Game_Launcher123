using System;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Discovery.Providers;

namespace RadialLauncher.Discovery;

/// <summary>Runs the existing providers without initializing cache, logs, watchers, or UI.</summary>
public static class DiscoverySnapshotRunner
{
    public static int Run()
    {
        try
        {
            var providers = new IGameProvider[]
            {
                new SteamProvider(), new EpicProvider(), new GogProvider(), new XboxProvider(),
                new EAProvider(), new UbisoftProvider(), new BattleNetProvider(),
                new RegistryProvider(), new FolderScanProvider(), new ManualProvider(),
            };
            var results = Task.WhenAll(providers.Select(provider => provider.DiscoverAsync(CancellationToken.None)))
                .GetAwaiter().GetResult();
            var games = GameDiscoveryService.MergeAndDedup(results.Select(result => result.ToArray()).ToArray());
            var json = JsonSerializer.Serialize(games, new JsonSerializerOptions { WriteIndented = true });
            Console.Out.WriteLine(json);
            return 0;
        }
        catch
        {
            return 1;
        }
    }
}
