using RadialLauncher;
using RadialLauncher.Discovery;
using RadialLauncher.Discovery.Providers;
using System.Text.Json;
using Xunit;

namespace RadialLauncher.Tests;

public class ProviderAndDedupTests
{
    [Fact]
    public void BattleNetProductMappingLoadsFromSharedDataFile()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "assets", "data", "battlenet_products.json");
        using var document = JsonDocument.Parse(File.ReadAllText(path));
        var products = document.RootElement;
        Assert.Equal(16, products.EnumerateObject().Count());
        Assert.Equal("World of Warcraft", products.GetProperty("wow").GetString());
        Assert.Equal("Overwatch 2", products.GetProperty("pro").GetString());

        var mappings = typeof(BattleNetProvider).GetField("KnownProducts",
            System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static)!.GetValue(null)
            as IReadOnlyDictionary<string, string>;
        Assert.NotNull(mappings);
        Assert.Equal(products.EnumerateObject().Count(), mappings!.Count);
        Assert.Equal("Diablo IV", mappings["FEN"]);
    }

    [Fact]
    public void BattleNetProductMatchingRequiresAnExactNormalizedFolderName()
    {
        var method = typeof(BattleNetProvider).GetMethod(
            "MatchKnownProductUid", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static)!;

        Assert.Equal("wow", method.Invoke(null, new object[] { "World of Warcraft" }));
        Assert.Null(method.Invoke(null, new object[] { "Warcraft" }));
    }

    [Fact]
    public void XboxUniqueIdsKeepPackageVersionsDistinct()
    {
        var method = typeof(XboxProvider).GetMethod(
            "BuildUniqueId", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Static)!;
        string versionOne = (string)method.Invoke(null, new object[] { "Example Game", "", "Example.Identity", "1.0.0" })!;
        string versionTwo = (string)method.Invoke(null, new object[] { "Example Game", "", "Example.Identity", "2.0.0" })!;
        string packageId = (string)method.Invoke(null, new object[] { "Example Game", "Example.Package_123!App", "", "" })!;

        Assert.NotEqual(versionOne, versionTwo);
        Assert.StartsWith("Xbox_PFN_", packageId);
    }

    [Fact]
    public void UrlShortcutsInSameFolder_AreNotDedupedTogether()
    {
        // Two distinct .url shortcuts located in the same Desktop / Games shortcut folder
        var shortcut1 = new DetectedGame(
            Name: "Game 1",
            Source: "FolderScan",
            LaunchTarget: @"D:\Fixtures\Desktop\Games\Game1.url",
            LaunchArgs: "",
            InstallDir: "", // Bug-08 fix: empty string instead of directory path
            ExePath: "",
            SteamAppId: "",
            UniqueId: @"FolderScan_D:\Fixtures\Desktop\Games\Game1.url"
        );

        var shortcut2 = new DetectedGame(
            Name: "Game 2",
            Source: "FolderScan",
            LaunchTarget: @"D:\Fixtures\Desktop\Games\Game2.url",
            LaunchArgs: "",
            InstallDir: "",
            ExePath: "",
            SteamAppId: "",
            UniqueId: @"FolderScan_D:\Fixtures\Desktop\Games\Game2.url"
        );

        var results = new[] { new[] { shortcut1, shortcut2 } };
        var deduped = GameDiscoveryService.MergeAndDedup(results);

        Assert.Equal(2, deduped.Count);
    }

    [Fact]
    public void UrlShortcutIconExecutableDoesNotDeduplicateDistinctShortcuts()
    {
        var first = new DetectedGame(
            "Game One", "FolderScan", "steam://rungameid/1001", "", "",
            @"C:\Program Files\Steam\Steam.exe", "", "URL_game_one");
        var second = new DetectedGame(
            "Game Two", "FolderScan", "steam://rungameid/1002", "", "",
            @"C:\Program Files\Steam\Steam.exe", "", "URL_game_two");

        var deduped = GameDiscoveryService.MergeAndDedup(new[] { new[] { first, second } });

        Assert.Equal(2, deduped.Count);
    }

    [Fact]
    public void NameNormalizer_PreservesWordsWithSubstrings()
    {
        // BUG-07: "Expedition 33" should NOT have "edition" stripped out from within "Expedition"
        string normalized = NameNormalizer.Normalize("Expedition 33");
        Assert.Equal("expedition 33", normalized);

        // However, standalone edition words SHOULD still be stripped
        string withEdition = NameNormalizer.Normalize("The Witcher 3: Wild Hunt - Game of the Year Edition");
        Assert.DoesNotContain("edition", withEdition);
    }

    [Fact]
    public void HelperExecutables_AreProperlyIdentifiedAndRejected()
    {
        // BUG-04: Helper / uninstaller / crash reporter executables must be rejected
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\unins000.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\Uninstall.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\CrashReporter.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\UnityCrashHandler64.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\DXSETUP.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\vcredist_x64.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\EasyAntiCheat_Setup.exe"));
        Assert.True(Config.IsHelperExecutable(@"C:\Games\Game\GameUpdater.exe"));

        // Legitimate game executables must NOT be rejected
        Assert.False(Config.IsHelperExecutable(@"C:\Games\EldenRing\eldenring.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\Cyberpunk2077\bin\x64\Cyberpunk2077.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\Hades\Hades.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\Agent\Agent.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\Report\Report.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\The Update\TheUpdate.exe"));
        Assert.False(Config.IsHelperExecutable(@"C:\Games\Patch\Patch.exe"));
    }

    [Fact]
    public void PrimaryExecutableSelection_PrefersShippingBinaryAndIsDeterministic()
    {
        string smallShipping = @"C:\Games\Binaries\Win64\Game-Win64-Shipping.exe";
        string largeLauncher = @"C:\Games\GameLauncher.exe";
        string expected = ExecutableClassifier.SelectPrimaryExecutable(
            new[] { largeLauncher, smallShipping },
            "Game",
            path => path == largeLauncher ? 900_000 : 10) ?? "";

        Assert.Equal(smallShipping, expected);

        string selectedByName = ExecutableClassifier.SelectPrimaryExecutable(
            new[] { @"C:\Games\Zeta.exe", @"C:\Games\Alpha.exe" },
            sizeProvider: _ => 10) ?? "";
        Assert.Equal(@"C:\Games\Alpha.exe", selectedByName);
    }

    [Fact]
    public void MergeAndDedup_PreservesLegitimateDistinctStorePurchases()
    {
        var steamGame = new DetectedGame(
            Name: "Control",
            Source: "Steam",
            LaunchTarget: "steam://rungameid/870780",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Steam\steamapps\common\Control",
            ExePath: @"C:\Games\Steam\steamapps\common\Control\Control.exe",
            SteamAppId: "870780",
            UniqueId: "Steam_870780"
        );

        var gogGame = new DetectedGame(
            Name: "Control Ultimate Edition",
            Source: "GOG",
            LaunchTarget: "goggalaxy://openGameView/123456",
            LaunchArgs: "",
            InstallDir: @"D:\GOG Games\Control",
            ExePath: @"D:\GOG Games\Control\Control.exe",
            SteamAppId: "",
            UniqueId: "GOG_123456"
        );

        var results = new[] { new[] { steamGame }, new[] { gogGame } };
        var deduped = GameDiscoveryService.MergeAndDedup(results);

        // Installed in completely different directories on distinct platforms
        Assert.Equal(2, deduped.Count);
    }
}
