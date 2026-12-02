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
        string root = TestSandbox.CreateDir("steam-manifest");
        string steamapps = Path.Combine(root, "steamapps");
        Directory.CreateDirectory(steamapps);
        File.WriteAllText(Path.Combine(steamapps, "appmanifest_990001.acf"),
            "\"AppState\" { \"appid\" \"990001\" \"name\" \"Game One\" " +
            "\"installdir\" \"GameOne\" \"StateFlags\" \"4\" }");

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
