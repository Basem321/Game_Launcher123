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
        string root = CreateFixtureDirectory();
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

    [Fact]
    public async Task SelectsShippingBinaryInsteadOfAlphabeticallyEarlierCrashHandler()
    {
        string root = CreateFixtureDirectory();
        string steamapps = Path.Combine(root, "steamapps");
        string installDir = Path.Combine(steamapps, "common", "GameOne");
        string shippingDir = Path.Combine(installDir, "Binaries", "Win64");
        Directory.CreateDirectory(shippingDir);
        Directory.CreateDirectory(steamapps);
        File.WriteAllText(Path.Combine(steamapps, "appmanifest_990002.acf"),
            "\"AppState\" { \"appid\" \"990002\" \"name\" \"Game One\" " +
            "\"installdir\" \"GameOne\" \"StateFlags\" \"4\" }");
        File.WriteAllBytes(Path.Combine(installDir, "A_UnityCrashHandler64.exe"), new byte[100]);
        File.WriteAllBytes(Path.Combine(installDir, "GameLauncher.exe"), new byte[1000]);
        string shippingExe = Path.Combine(shippingDir, "GameOne-Win64-Shipping.exe");
        File.WriteAllBytes(shippingExe, new byte[10]);

        try
        {
            var games = await new SteamProvider(root).DiscoverAsync(CancellationToken.None);

            Assert.Single(games);
            Assert.Equal(shippingExe, games[0].ExePath);
        }
        finally
        {
            if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        }
    }

    private static string CreateFixtureDirectory()
    {
        string root = Path.Combine(
            TestSandbox.RepoRoot,
            "artifacts",
            "test-data",
            "review-audit",
            "launcher",
            "steam-manifest",
            Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        return root;
    }
}
