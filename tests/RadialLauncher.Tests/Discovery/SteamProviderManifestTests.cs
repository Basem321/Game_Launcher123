using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery.Providers;

namespace RadialLauncher.Tests.Discovery;

public sealed class SteamProviderManifestTests
{
    [Fact]
    public async Task IgnoresInstalledManifestWhenInstallDirectoryIsMissing()
    {
        string root = Path.Combine(Path.GetTempPath(), "RadialLauncherSteamTests", Guid.NewGuid().ToString("N"));
        string steamapps = Path.Combine(root, "steamapps");
        Directory.CreateDirectory(steamapps);
        File.WriteAllText(Path.Combine(steamapps, "appmanifest_1625450.acf"),
            "\"AppState\" { \"appid\" \"1625450\" \"name\" \"Muck\" " +
            "\"installdir\" \"Muck\" \"StateFlags\" \"4\" }");

        try
        {
            var games = await new SteamProvider(root).DiscoverAsync(CancellationToken.None);
            Assert.Empty(games);
        }
        finally
        {
            if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        }
    }
}
