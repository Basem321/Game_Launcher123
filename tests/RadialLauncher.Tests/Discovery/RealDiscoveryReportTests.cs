using System.Security.Cryptography;
using RadialLauncher.Discovery;
using RadialLauncher.Infrastructure.Storage;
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
        string tempRoot = TestSandbox.CreateDir("discovery");
        var paths = new AppPaths(tempRoot, Path.Combine(tempRoot, "groups"));
        string liveLibrary = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher", "library.json");
        string liveLibraryHashBefore = HashFile(liveLibrary);

        try
        {
            GameDiscoveryService.Initialize(forceRescan: true, paths: paths);
            var games = await GameDiscoveryService.RescanAsync(CancellationToken.None);
            Assert.True(File.Exists(Path.Combine(tempRoot, "library.json")));
            Assert.Equal(liveLibraryHashBefore, HashFile(liveLibrary));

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
        finally
        {
            if (Directory.Exists(tempRoot)) Directory.Delete(tempRoot, recursive: true);
        }
    }

    private static string HashFile(string path) => File.Exists(path)
        ? Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)))
        : null;
}

