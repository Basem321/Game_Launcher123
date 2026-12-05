using RadialLauncher.Discovery;

namespace RadialLauncher.Tests;

public class DedupTests
{
    [Fact]
    public void FailedProviderKeepsItsPreviouslyDiscoveredGames()
    {
        var cachedSteam = new DetectedGame(
            Name: "Old Steam Game",
            Source: "Steam",
            LaunchTarget: "steam://rungameid/100",
            LaunchArgs: "",
            InstallDir: @"C:\Games\OldSteamGame",
            ExePath: @"C:\Games\OldSteamGame\game.exe",
            SteamAppId: "100",
            UniqueId: "Steam_100");
        var freshEpic = new DetectedGame(
            Name: "New Epic Game",
            Source: "Epic",
            LaunchTarget: "com.epicgames.launcher://apps/new",
            LaunchArgs: "",
            InstallDir: @"C:\Games\NewEpicGame",
            ExePath: @"C:\Games\NewEpicGame\game.exe",
            SteamAppId: "",
            UniqueId: "Epic_new");

        var merged = GameDiscoveryService.MergePreservingFailedProviderGames(
            new[] { freshEpic },
            new[] { cachedSteam },
            new[] { "Steam" });

        Assert.Contains(merged, game => game.UniqueId == "Steam_100");
        Assert.Contains(merged, game => game.UniqueId == "Epic_new");
    }

    [Fact]
    public void SteamTakesPriorityOverRegistryAndFolderScan()
    {
        var steamGame = new DetectedGame(
            Name: "Elden Ring",
            Source: "Steam",
            LaunchTarget: "steam://rungameid/1245620",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Steam\steamapps\common\ELDEN RING",
            ExePath: @"C:\Games\Steam\steamapps\common\ELDEN RING\eldenring.exe",
            SteamAppId: "1245620",
            UniqueId: "Steam_1245620"
        );

        var registryGame = new DetectedGame(
            Name: "ELDEN RING™",
            Source: "Registry",
            LaunchTarget: @"C:\Games\Steam\steamapps\common\ELDEN RING\eldenring.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Steam\steamapps\common\ELDEN RING",
            ExePath: @"C:\Games\Steam\steamapps\common\ELDEN RING\eldenring.exe",
            SteamAppId: "",
            UniqueId: "Reg_eldenring"
        );

        var folderGame = new DetectedGame(
            Name: "ELDEN RING",
            Source: "FolderScan",
            LaunchTarget: @"C:\Games\Steam\steamapps\common\ELDEN RING\eldenring.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Steam\steamapps\common\ELDEN RING",
            ExePath: @"C:\Games\Steam\steamapps\common\ELDEN RING\eldenring.exe",
            SteamAppId: "",
            UniqueId: "FS_eldenring"
        );

        // Feed results in reverse priority order
        var results = new[]
        {
            new[] { folderGame },
            new[] { registryGame },
            new[] { steamGame }
        };

        var deduped = GameDiscoveryService.MergeAndDedup(results);

        Assert.Single(deduped);
        Assert.Equal("Steam", deduped[0].Source);
        Assert.Equal("Steam_1245620", deduped[0].UniqueId);
    }

    [Fact]
    public void DedupesByInstallDirEvenIfNamesDifferSlightly()
    {
        var epicGame = new DetectedGame(
            Name: "Grand Theft Auto V: Premium Edition",
            Source: "Epic",
            LaunchTarget: "com.epicgames.launcher://apps/gta?action=launch",
            LaunchArgs: "",
            InstallDir: @"C:\Games\GTAV",
            ExePath: @"C:\Games\GTAV\GTA5.exe",
            SteamAppId: "",
            UniqueId: "Epic_gta"
        );

        var folderGame = new DetectedGame(
            Name: "GTA V",
            Source: "FolderScan",
            LaunchTarget: @"C:\Games\GTAV\GTA5.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Games\GTAV",
            ExePath: @"C:\Games\GTAV\GTA5.exe",
            SteamAppId: "",
            UniqueId: "FS_gtav"
        );

        var results = new[]
        {
            new[] { folderGame },
            new[] { epicGame }
        };

        var deduped = GameDiscoveryService.MergeAndDedup(results);

        Assert.Single(deduped);
        Assert.Equal("Epic", deduped[0].Source);
    }

    [Fact]
    public void PreservesDistinctGames()
    {
        var game1 = new DetectedGame(
            Name: "Muck",
            Source: "Steam",
            LaunchTarget: "steam://rungameid/1625450",
            LaunchArgs: "",
            InstallDir: @"C:\Games\Steam\steamapps\common\Muck",
            ExePath: @"C:\Games\Steam\steamapps\common\Muck\Muck.exe",
            SteamAppId: "1625450",
            UniqueId: "Steam_1625450"
        );

        var game2 = new DetectedGame(
            Name: "VALORANT",
            Source: "FolderScan",
            LaunchTarget: @"C:\Riot Games\VALORANT\live\VALORANT.exe",
            LaunchArgs: "",
            InstallDir: @"C:\Riot Games\VALORANT\live",
            ExePath: @"C:\Riot Games\VALORANT\live\VALORANT.exe",
            SteamAppId: "",
            UniqueId: "FS_valorant"
        );

        var results = new[] { new[] { game1 }, new[] { game2 } };
        var deduped = GameDiscoveryService.MergeAndDedup(results);

        Assert.Equal(2, deduped.Count);
    }
}

