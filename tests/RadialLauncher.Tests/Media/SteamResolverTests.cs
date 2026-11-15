using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery;
using Xunit;

namespace RadialLauncher.Tests;

public class SteamResolverTests
{
    [Fact]
    public async Task SetOverride_SavesAndResolvesDisplayName()
    {
        // BUG-11: SetOverride should store both AppID and DisplayName, and resolve them accurately
        string testUniqueId = $"CustomUnique_{Guid.NewGuid():N}";
        string expectedAppId = "1091500"; // Cyberpunk 2077
        string expectedDisplayName = "Cyberpunk 2077 (Modded)";

        var testGame = new DetectedGame(
            Name: "Cyberpunk 2077 Original",
            Source: "FolderScan",
            LaunchTarget: @"C:\Games\Cyberpunk2077\bin\x64\Cyberpunk2077.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Cyberpunk2077",
            ExePath: @"C:\Games\Cyberpunk2077\bin\x64\Cyberpunk2077.exe",
            SteamAppId: "",
            UniqueId: testUniqueId
        );

        SteamIdResolver.SetOverride(testUniqueId, expectedAppId, expectedDisplayName);

        var result = await SteamIdResolver.ResolveAsync(testGame, CancellationToken.None);

        Assert.Equal(expectedAppId, result.AppId);
        Assert.Equal(expectedDisplayName, result.DisplayName);
    }

    [Fact]
    public async Task SetOverride_RejectsSpacewarAppId480()
    {
        string testUniqueId = $"SpacewarTest_{Guid.NewGuid():N}";

        var testGame = new DetectedGame(
            Name: "Spacewar Test Game",
            Source: "FolderScan",
            LaunchTarget: @"C:\Games\Test\test.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Test",
            ExePath: @"C:\Games\Test\test.exe",
            SteamAppId: "",
            UniqueId: testUniqueId
        );

        SteamIdResolver.SetOverride(testUniqueId, "480", "Spacewar Game");

        // Should not apply 480 as an override
        var result = await SteamIdResolver.ResolveAsync(testGame, CancellationToken.None);
        Assert.NotEqual("480", result.AppId);
    }
}
