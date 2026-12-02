using System;
using System.IO;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class JsonConfigTests
{
    [Fact]
    public void FromJsonFile_ParsesItemsAndFranchiseArraysCorrectly()
    {
        string tempJson = Path.Combine(Path.GetTempPath(), $"radial_test_{Guid.NewGuid():N}.json");
        try
        {
            string json = """
            {
              "name": "Action RPGs",
              "accent": "#FF5500",
              "center": "gamble",
              "items": [
                {
                  "name": "Dark Souls Remastered",
                  "path": "C:\\Games\\DS1\\DarkSoulsRemastered.exe",
                  "franchise": [
                    { "name": "Dark Souls II", "path": "C:\\Games\\DS2\\DarkSoulsII.exe" },
                    { "name": "Dark Souls III", "path": "C:\\Games\\DS3\\DarkSoulsIII.exe" }
                  ]
                },
                {
                  "name": "Elden Ring",
                  "path": "C:\\Games\\EldenRing\\eldenring.exe"
                }
              ]
            }
            """;
            File.WriteAllText(tempJson, json);

            GroupConfig group = Config.FromJsonFile(tempJson);

            Assert.NotNull(group);
            Assert.Equal("Action RPGs", group.Name);
            Assert.Equal("#FF5500", group.Accent);
            Assert.Equal("gamble", group.Center);
            Assert.Equal(2, group.Items.Count);

            var ds1 = group.Items[0];
            Assert.Equal("Dark Souls Remastered", ds1.Label);
            Assert.NotNull(ds1.Franchise);
            Assert.Equal(2, ds1.Franchise.Count);
            Assert.Equal("Dark Souls II", ds1.Franchise[0].Label);
            Assert.Equal("Dark Souls III", ds1.Franchise[1].Label);

            var er = group.Items[1];
            Assert.Equal("Elden Ring", er.Label);
            Assert.Null(er.Franchise);
        }
        finally
        {
            if (File.Exists(tempJson)) File.Delete(tempJson);
        }
    }

    [Fact]
    public void FromJsonFile_HandlesEmptyArraysGracefully()
    {
        string tempJson = Path.Combine(Path.GetTempPath(), $"radial_empty_{Guid.NewGuid():N}.json");
        try
        {
            string json = """
            {
              "name": "Empty Wheel",
              "items": []
            }
            """;
            File.WriteAllText(tempJson, json);

            GroupConfig group = Config.FromJsonFile(tempJson);

            // Empty items fallback returns GamesHub
            Assert.NotNull(group);
        }
        finally
        {
            if (File.Exists(tempJson)) File.Delete(tempJson);
        }
    }

    [Fact]
    public void FromJsonFile_PreservesGambleCenterOption()
    {
        string tempJson = Path.Combine(Path.GetTempPath(), $"radial_gamble_{Guid.NewGuid():N}.json");
        try
        {
            string json = """
            {
              "name": "Gamble Wheel",
              "center": "gamble",
              "items": [
                { "name": "Game A", "path": "C:\\Games\\A.exe" }
              ]
            }
            """;
            File.WriteAllText(tempJson, json);

            GroupConfig group = Config.FromJsonFile(tempJson);

            Assert.NotNull(group);
            Assert.Equal("gamble", group.Center);
        }
        finally
        {
            if (File.Exists(tempJson)) File.Delete(tempJson);
        }
    }

    [Fact]
    public void IsExcludedGame_RejectsNonGameAppsAndHelperExes()
    {
        // Rejects non-game software shortcuts and helper exes
        Assert.True(Config.IsExcludedGame("Cursor", $@"{Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)}\Desktop\Cursor.lnk"));
        Assert.True(Config.IsExcludedGame("Flowgorithm", $@"{Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)}\Desktop\Flowgorithm.lnk"));
        Assert.True(Config.IsExcludedGame("NetMod", $@"{Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)}\Desktop\NetMod.lnk"));
        Assert.True(Config.IsExcludedGame("language.changer", @"C:\Games\DS2\language.changer.exe"));
        Assert.True(Config.IsExcludedGame("Language Selector", @"C:\Games\ER\Language Selector.exe"));
        Assert.True(Config.IsExcludedGame("Open", ""));
        Assert.True(Config.IsExcludedGame("Show in Folder", @"C:\Windows\explorer.exe"));

        // Accepts actual games
        Assert.False(Config.IsExcludedGame("Elden Ring", @"C:\Games\ELDEN RING\Game\eldenring.exe"));
        Assert.False(Config.IsExcludedGame("Dark Souls II", @"C:\Games\DS2\DarkSoulsII.exe"));
        Assert.False(Config.IsExcludedGame("Bloodborne", @"C:\Games\Bloodborne\Bloodborne.exe"));
    }
}

