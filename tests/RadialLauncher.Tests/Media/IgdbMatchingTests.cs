using System.Text.Json;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class IgdbMatchingTests
{
    [Fact]
    public void PickBestMatch_SelectsHighestSimilarity_WhenAboveThreshold()
    {
        string mockJson = @"[
            { ""id"": 100, ""name"": ""VALORANT Mobile"" },
            { ""id"": 101, ""name"": ""VALORANT"" },
            { ""id"": 102, ""name"": ""Valorant Champions"" }
        ]";

        using var doc = JsonDocument.Parse(mockJson);
        var best = IgdbMediaService.PickBestMatch(doc.RootElement, "VALORANT");

        Assert.NotNull(best);
        Assert.Equal(101, best.Value.GetProperty("id").GetInt32());
        Assert.Equal("VALORANT", best.Value.GetProperty("name").GetString());
    }

    [Fact]
    public void PickBestMatch_ReturnsNull_WhenSimilarityBelowThreshold()
    {
        string mockJson = @"[
            { ""id"": 200, ""name"": ""Grand Theft Auto V"" },
            { ""id"": 201, ""name"": ""Cyberpunk 2077"" }
        ]";

        using var doc = JsonDocument.Parse(mockJson);
        var best = IgdbMediaService.PickBestMatch(doc.RootElement, "Hollow Knight");

        Assert.Null(best);
    }

    [Fact]
    public void MapToMediaInfo_ExtractsCoverHeroAndYoutubeVideoCorrectly()
    {
        string mockGameJson = @"{
            ""id"": 1234,
            ""name"": ""VALORANT"",
            ""summary"": ""A 5v5 character-based tactical shooter."",
            ""genres"": [
                { ""id"": 5, ""name"": ""Shooter"" },
                { ""id"": 15, ""name"": ""Tactical"" }
            ],
            ""cover"": {
                ""id"": 555,
                ""image_id"": ""co2m5q""
            },
            ""artworks"": [
                { ""id"": 777, ""image_id"": ""ar1abc"" }
            ],
            ""videos"": [
                { ""id"": 999, ""video_id"": ""e_E9W2vsRbA"" }
            ]
        }";

        using var doc = JsonDocument.Parse(mockGameJson);
        var media = IgdbMediaService.MapToMediaInfo(doc.RootElement, "VALORANT");

        Assert.NotNull(media);
        Assert.Equal("VALORANT", media.Title);
        Assert.Equal("Shooter / Tactical", media.Genre);
        Assert.Equal("A 5v5 character-based tactical shooter.", media.Description);
        Assert.Equal("https://images.igdb.com/igdb/image/upload/t_cover_big/co2m5q.jpg", media.CoverUrl);
        Assert.Equal("https://images.igdb.com/igdb/image/upload/t_1080p/ar1abc.jpg", media.HeroUrl);
        Assert.Equal("e_E9W2vsRbA", media.VideoUrl);
        Assert.Equal("youtube", media.VideoType);
        Assert.Equal("IGDB", media.Source);
    }

    [Fact]
    public void MapToMediaInfo_FallsBackToScreenshot_WhenArtworksEmpty()
    {
        string mockGameJson = @"{
            ""id"": 5678,
            ""name"": ""Indie Game"",
            ""summary"": ""A cool indie game."",
            ""cover"": { ""image_id"": ""co_indie"" },
            ""artworks"": [],
            ""screenshots"": [
                { ""id"": 888, ""image_id"": ""sc_indie_hero"" }
            ]
        }";

        using var doc = JsonDocument.Parse(mockGameJson);
        var media = IgdbMediaService.MapToMediaInfo(doc.RootElement, "Indie Game");

        Assert.NotNull(media);
        Assert.Equal("https://images.igdb.com/igdb/image/upload/t_1080p/sc_indie_hero.jpg", media.HeroUrl);
        Assert.Equal("IGDB", media.Source);
    }
}

