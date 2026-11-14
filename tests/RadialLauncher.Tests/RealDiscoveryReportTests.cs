using RadialLauncher.Discovery;
using Xunit.Abstractions;

namespace RadialLauncher.Tests;

public class RealDiscoveryReportTests
{
    private readonly ITestOutputHelper _output;

    public RealDiscoveryReportTests(ITestOutputHelper output)
    {
        _output = output;
    }

    [Fact]
    public async Task DiscoverOnCurrentMachineAndPrintReport()
    {
        GameDiscoveryService.Initialize();
        var games = await GameDiscoveryService.RescanAsync(CancellationToken.None);

        _output.WriteLine($"=== Game Discovery Report ===");
        _output.WriteLine($"Total Unique Discovered Games: {games.Count}");
        _output.WriteLine("---------------------------------------------");

        var bySource = games.GroupBy(g => g.Source).OrderBy(g => g.Key);
        foreach (var group in bySource)
        {
            _output.WriteLine($"[{group.Key}] ({group.Count()} games):");
            foreach (var g in group)
            {
                var iconTarget = !string.IsNullOrEmpty(g.ExePath) ? g.ExePath : g.LaunchTarget;
                var icon = Icons.Get(iconTarget);
                _output.WriteLine($"  - {g.Name} (ID: {g.UniqueId}, IconLoaded: {icon != null}, Target: {g.LaunchTarget})");
            }
        }

        Assert.NotNull(games);
    }
}

