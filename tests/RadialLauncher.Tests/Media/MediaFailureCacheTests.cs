using System;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class MediaFailureCacheTests
{
    private static readonly string Unique = $"Unit_{Guid.NewGuid():N}";

    [Fact]
    public void Record_MakesSourceBlocked_WithReason()
    {
        MediaFailureCache.Clear(Unique);
        MediaFailureCache.Record(Unique, "IGDB", MediaFailureKind.NotFound);

        Assert.True(MediaFailureCache.IsBlocked(Unique, "IGDB", out string reason));
        Assert.Contains("not found", reason, StringComparison.OrdinalIgnoreCase);
        Assert.Contains("retry after", reason, StringComparison.OrdinalIgnoreCase);
    }

    [Fact]
    public void DifferentSource_NotBlocked()
    {
        MediaFailureCache.Clear(Unique);
        MediaFailureCache.Record(Unique, "Steam", MediaFailureKind.NotFound);

        Assert.True(MediaFailureCache.IsBlocked(Unique, "Steam", out _));
        // Failure is per (UniqueId + source): another source still runs.
        Assert.False(MediaFailureCache.IsBlocked(Unique, "IGDB", out _));
    }

    [Fact]
    public void Clear_Game_UnblocksAllSources()
    {
        MediaFailureCache.Clear(Unique);
        MediaFailureCache.Record(Unique, "IGDB", MediaFailureKind.NetworkError);
        MediaFailureCache.Record(Unique, "SteamGridDB", MediaFailureKind.NotFound);

        MediaFailureCache.Clear(Unique);

        Assert.False(MediaFailureCache.IsBlocked(Unique, "IGDB", out _));
        Assert.False(MediaFailureCache.IsBlocked(Unique, "SteamGridDB", out _));
    }

    [Fact]
    public void ClearAll_UnblocksEverything()
    {
        MediaFailureCache.Record(Unique, "Wikipedia", MediaFailureKind.NotFound);
        MediaFailureCache.ClearAll();

        Assert.False(MediaFailureCache.IsBlocked(Unique, "Wikipedia", out _));
    }

    [Theory]
    [InlineData("invalid key (401)", MediaFailureKind.InvalidKey)]
    [InlineData("invalid key (403)", MediaFailureKind.InvalidKey)]
    [InlineData("rate limited (429)", MediaFailureKind.RateLimited)]
    [InlineData("network: HttpRequestException", MediaFailureKind.NetworkError)]
    [InlineData("no match after 2 candidate searches", MediaFailureKind.NotFound)]
    [InlineData("skipped: missing key", null)]
    public void RecordFromStatus_ClassifiesProviderStatus(string status, MediaFailureKind? expected)
    {
        string unique = $"Classify_{Guid.NewGuid():N}";
        MediaFailureCache.Clear(unique);
        MediaFailureCache.RecordFromStatus(unique, "IGDB", status);

        bool blocked = MediaFailureCache.IsBlocked(unique, "IGDB", out _);
        Assert.Equal(expected != null, blocked);
        if (expected != null)
        {
            MediaFailureCache.IsBlocked(unique, "IGDB", out string reason);
            string described = expected switch
            {
                MediaFailureKind.InvalidKey => "invalid key",
                MediaFailureKind.RateLimited => "rate limited",
                MediaFailureKind.NetworkError => "network error",
                MediaFailureKind.NotFound => "not found",
                _ => ""
            };
            Assert.Contains(described, reason, StringComparison.OrdinalIgnoreCase);
        }
    }

    [Fact]
    public void Ttl_NotFoundSevenDays_Retryable24Hours_NotAGame30Days()
    {
        Assert.Equal(TimeSpan.FromDays(7), MediaFailureCache.TtlFor(MediaFailureKind.NotFound));
        Assert.Equal(TimeSpan.FromHours(24), MediaFailureCache.TtlFor(MediaFailureKind.NetworkError));
        Assert.Equal(TimeSpan.FromHours(24), MediaFailureCache.TtlFor(MediaFailureKind.RateLimited));
        Assert.Equal(TimeSpan.FromHours(24), MediaFailureCache.TtlFor(MediaFailureKind.InvalidKey));
        Assert.Equal(TimeSpan.FromDays(30), MediaFailureCache.TtlFor(MediaFailureKind.NotAGame));
    }

    [Fact]
    public void GetKind_ReturnsRecordedKind_AndNullForUnknown()
    {
        string unique = $"GetKind_{Guid.NewGuid():N}";
        MediaFailureCache.Record(unique, "Steam", MediaFailureKind.RateLimited);
        Assert.Equal(MediaFailureKind.RateLimited, MediaFailureCache.GetKind(unique, "Steam"));
        Assert.Null(MediaFailureCache.GetKind(unique, "IGDB"));
        Assert.Null(MediaFailureCache.GetKind(null, "Steam"));
        Assert.Null(MediaFailureCache.GetKind(unique, ""));
        MediaFailureCache.Clear(unique);
    }

    [Fact]
    public void UnknownGame_IsNeverBlocked()
    {
        Assert.False(MediaFailureCache.IsBlocked("", "IGDB", out _));
        Assert.False(MediaFailureCache.IsBlocked(null, "IGDB", out _));
        Assert.False(MediaFailureCache.IsBlocked("never_recorded_game", "IGDB", out _));
    }
}
