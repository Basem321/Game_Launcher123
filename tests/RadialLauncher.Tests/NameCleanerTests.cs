using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Discovery;
using RadialLauncher.Discovery.Util;
using Xunit;

namespace RadialLauncher.Tests;

public class NameCleanerTests
{
    [Theory]
    [InlineData("ELDEN.RING.v1.10.1-CODEX", "ELDEN RING")]
    [InlineData("Cyberpunk.2077.Build.12345.[FitGirl.Repack]", "Cyberpunk 2077")]
    [InlineData("The.Witcher.3.Wild.Hunt.GOTY.Update.5-RUNE", "The Witcher 3 Wild Hunt")]
    [InlineData("Hollow_Knight_v1.5.78_GOG", "Hollow Knight")]
    [InlineData("Dark Souls III [DODI Repack]", "Dark Souls III")]
    [InlineData("Grand.Theft.Auto.V.v1.0.2802.Crack.Fixed-RELOADED", "Grand Theft Auto V")]
    [InlineData("Red.Dead.Redemption.2.Build.1436.28-EMPRESS", "Red Dead Redemption 2")]
    [InlineData("Baldurs.Gate.3.v4.1.1.3624941-FLT", "Baldurs Gate 3")]
    [InlineData("Hogwarts.Legacy.Deluxe.Edition-EMPRESS", "Hogwarts Legacy")]
    [InlineData("Sekiro.Shadows.Die.Twice.GOTY.Edition.v1.06-CODEX", "Sekiro Shadows Die Twice")]
    public void Clean_RemovesJunkVersionsAndReleaseGroups(string input, string expected)
    {
        string actual = NameCleaner.Clean(input);
        Assert.Equal(expected, actual, ignoreCase: true);
    }

    [Theory]
    [InlineData("game.exe", true)]
    [InlineData("launcher.exe", true)]
    [InlineData("Game-Win64-Shipping.exe", true)]
    [InlineData("start.exe", true)]
    [InlineData("unins000.exe", true)]
    [InlineData("Bloodborne.exe", false)]
    [InlineData("RobloxPlayerBeta.exe", false)]
    [InlineData("Cyberpunk2077.exe", false)]
    public void IsGenericExeName_IdentifiesGenericsCorrectly(string exeName, bool expectedGeneric)
    {
        bool actual = NameCleaner.IsGenericExeName(exeName);
        Assert.Equal(expectedGeneric, actual);
    }

    [Fact]
    public void LevenshteinSimilarity_CalculatesAccurately()
    {
        // Identical
        double sim1 = NameCleaner.LevenshteinSimilarity("Elden Ring", "Elden Ring");
        Assert.Equal(1.0, sim1, 3);

        // High similarity (punctuation / casing difference)
        double sim2 = NameCleaner.LevenshteinSimilarity("Cyberpunk 2077", "Cyberpunk 2077™");
        Assert.True(sim2 >= 0.90, $"Expected >= 0.90 but was {sim2}");

        // Completely different
        double sim3 = NameCleaner.LevenshteinSimilarity("Elden Ring", "Cyberpunk 2077");
        Assert.True(sim3 < 0.40, $"Expected < 0.40 but was {sim3}");
    }

    [Fact]
    public async Task AppId480_IsTreatedAsUntrusted_AndRejected()
    {
        // Steam's placeholder AppID 480 must never be trusted anywhere in the resolver.
        Assert.True(SteamIdResolver.IsUntrustedAppId("480"));
        Assert.False(SteamIdResolver.IsUntrustedAppId("481"));
        Assert.False(SteamIdResolver.IsUntrustedAppId(null));

        // Unique id keeps the persisted resolution cache out of the way.
        var game = new DetectedGame(
            Name: "Spacewar",
            Source: "Steam",
            LaunchTarget: "steam://rungameid/480",
            LaunchArgs: "",
            InstallDir: "",
            ExePath: "",
            SteamAppId: "480",
            UniqueId: $"Steam_480_{Guid.NewGuid():N}"
        );

        var res = await SteamIdResolver.ResolveAsync(game, CancellationToken.None);

        // Should NOT return 480 as matched AppId even though the provider supplied it.
        Assert.NotEqual("480", res.AppId);
    }
}
