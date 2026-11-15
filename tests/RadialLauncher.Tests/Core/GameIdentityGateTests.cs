#nullable enable
using RadialLauncher.Discovery.Util;
using Xunit;

namespace RadialLauncher.Tests;

public class GameIdentityGateTests
{
    // ─── Spacewar / AppID 480 placeholder filter ──────────────────────────

    [Theory]
    [InlineData("Spacewar", null, true)]
    [InlineData("spacewar", "", true)]
    [InlineData("SPACEWAR", "12345", true)]
    [InlineData("Spacewar™", null, true)]
    [InlineData("Some Game", "480", true)]      // any title claiming AppID 480
    [InlineData("Elden Ring", "1245620", false)]
    [InlineData("Hollow Knight", null, false)]
    [InlineData("Valorant", null, false)]
    [InlineData("Space Marine 2", null, false)] // contains "space" but is not Spacewar
    [InlineData("Space War", null, false)]      // similar but a different title
    [InlineData(null, null, false)]
    [InlineData("", "", false)]
    public void IsPlaceholderTitle_FlagsSpacewarAndAppId480(string? name, string? appId, bool expected)
    {
        Assert.Equal(expected, GameIdentityGate.IsPlaceholderTitle(name, appId));
    }

    // ─── Not-a-game decision: Steam AND IGDB are the only authorities ─────

    [Fact]
    public void ShouldDrop_WhenBothAuthoritiesAnswerUnknown()
    {
        Assert.True(GameIdentityGate.ShouldDropAsNotAGame(
            isManual: false, hasManualOverride: false, steamNotFound: true, igdbNotFound: true));
    }

    [Theory]
    [InlineData(true,  false, true,  true)]  // manual entry is always kept
    [InlineData(false, true,  true,  true)]  // manual override is always kept
    [InlineData(false, false, false, true)]  // Steam knows it -> keep
    [InlineData(false, false, true,  false)] // IGDB knows it -> keep
    [InlineData(false, false, false, false)] // verified by Steam -> keep
    public void ShouldKeep_WhenAnyAuthorityKnowsOrUserPinned(
        bool isManual, bool hasManualOverride, bool steamNotFound, bool igdbNotFound)
    {
        Assert.False(GameIdentityGate.ShouldDropAsNotAGame(
            isManual, hasManualOverride, steamNotFound, igdbNotFound));
    }

    // ─── Verdict TTL ──────────────────────────────────────────────────────

    [Fact]
    public void NotAGameVerdict_LastThirtyDays()
    {
        Assert.Equal(TimeSpan.FromDays(30),
            MediaFailureCache.TtlFor(MediaFailureKind.NotAGame));
    }
}
