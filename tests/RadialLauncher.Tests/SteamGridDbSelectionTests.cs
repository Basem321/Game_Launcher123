using System;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class SteamGridDbSelectionTests
{
    private static SteamGridDbService.SteamGridAsset Asset(string url, int w, int h, double score) =>
        new() { Url = url, Width = w, Height = h, Score = score };

    [Fact]
    public void RankHeroes_ScoreFirst_ThenAspect_ThenArea()
    {
        var ranked = SteamGridDbService.RankHeroes(new[]
        {
            Asset("small", 1280, 720, 10),    // highest score wins even if smallest
            Asset("wide",  2560, 1080, 5),    // equal score with big, but farther from 16:9
            Asset("big",   1920, 1080, 5),    // equal score, exactly 16:9
        });

        Assert.Equal("small", ranked[0].Url);
        Assert.Equal("big", ranked[1].Url);
        Assert.Equal("wide", ranked[2].Url);
    }

    [Fact]
    public void RankHeroes_SameArea_ScoreAndAspectDecide()
    {
        var ranked = SteamGridDbService.RankHeroes(new[]
        {
            Asset("score2-far",   1920, 1080, 2),   // same size, lower score
            Asset("score9-close", 1920, 1080, 9),   // same size, higher score
        });

        Assert.Equal("score9-close", ranked[0].Url);
    }

    [Fact]
    public void PickBestLogo_And_PickBestGrid_UseHighestScore()
    {
        var assets = new[]
        {
            Asset("low", 512, 512, 3),
            Asset("high", 1024, 1024, 8),
        };

        Assert.Equal("high", SteamGridDbService.PickBestLogo(assets)!.Url);
        Assert.Equal("high", SteamGridDbService.PickBestGrid(assets)!.Url);
        Assert.Null(SteamGridDbService.PickBestLogo(Array.Empty<SteamGridDbService.SteamGridAsset>()));
    }
}
