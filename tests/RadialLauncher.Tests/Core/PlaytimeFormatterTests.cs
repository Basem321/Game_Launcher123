using System;
using RadialLauncher.Core.Theming;
using Xunit;

namespace RadialLauncher.Tests.Core;

public class PlaytimeFormatterTests
{
    [Fact]
    public void Format_ZeroMinutesAndNullDate_ReturnsNull()
    {
        var result = PlaytimeFormatter.Format(0, null);
        Assert.Null(result);
    }

    [Fact]
    public void Format_NegativeMinutesAndNullDate_ReturnsNull()
    {
        var result = PlaytimeFormatter.Format(-5, null);
        Assert.Null(result);
    }

    [Fact]
    public void Format_PlaytimeAndLastPlayed_FormatsCorrectly()
    {
        var now = new DateTime(2026, 11, 16, 12, 0, 0, DateTimeKind.Utc);
        var lastPlayed = now.AddDays(-3);

        // 2520 minutes = 42 hours
        var result = PlaytimeFormatter.Format(2520, lastPlayed, now);
        Assert.Equal("42 h · Last played 3 days ago", result);
    }

    [Fact]
    public void Format_OnlyPlaytime_ReturnsHoursOnly()
    {
        var result = PlaytimeFormatter.Format(90, null);
        Assert.Equal("1.5 h", result);
    }

    [Fact]
    public void Format_SubHourPlaytime_ReturnsMinutes()
    {
        var result = PlaytimeFormatter.Format(45, null);
        Assert.Equal("45 m", result);
    }

    [Fact]
    public void Format_OnlyLastPlayed_ReturnsLastPlayedOnly()
    {
        var now = new DateTime(2026, 11, 16, 12, 0, 0, DateTimeKind.Utc);
        var lastPlayed = now.AddHours(-2);

        var result = PlaytimeFormatter.Format(0, lastPlayed, now);
        Assert.Equal("Last played today", result);
    }

    [Fact]
    public void Format_LastPlayedYesterday_ReturnsYesterday()
    {
        var now = new DateTime(2026, 11, 16, 12, 0, 0, DateTimeKind.Utc);
        var lastPlayed = now.AddDays(-1);

        var result = PlaytimeFormatter.Format(0, lastPlayed, now);
        Assert.Equal("Last played yesterday", result);
    }

    [Fact]
    public void Format_LastPlayedMonthsAgo_ReturnsMonths()
    {
        var now = new DateTime(2026, 11, 16, 12, 0, 0, DateTimeKind.Utc);
        var lastPlayed = now.AddDays(-65);

        var result = PlaytimeFormatter.Format(0, lastPlayed, now);
        Assert.Equal("Last played 2 months ago", result);
    }

    [Fact]
    public void Format_LastPlayedYearsAgo_ReturnsYears()
    {
        var now = new DateTime(2026, 11, 16, 12, 0, 0, DateTimeKind.Utc);
        var lastPlayed = now.AddDays(-400);

        var result = PlaytimeFormatter.Format(0, lastPlayed, now);
        Assert.Equal("Last played 1 year ago", result);
    }
}
