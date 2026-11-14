#nullable enable
using System;
using System.Linq;
using RadialLauncher.Discovery.Util;
using Xunit;

namespace RadialLauncher.Tests;

public class NameCandidateGeneratorTests
{
    [Fact]
    public void Generate_ParentheticalName_YieldsRootAndBracketContent()
    {
        // "X (Y)" -> "X" and "Y" as independent candidates.
        var candidates = NameCandidateGenerator.Generate("ELDEN RING (Seamless Co-op)", 6);

        Assert.NotEmpty(candidates);
        Assert.Contains(candidates, c => c.Name.Contains("ELDEN RING", StringComparison.OrdinalIgnoreCase));
        Assert.Contains(candidates, c => c.Name.Contains("Seamless", StringComparison.OrdinalIgnoreCase) ||
                                         c.Name.Contains("Co-op", StringComparison.OrdinalIgnoreCase));
        // The parentheses themselves are stripped from the main candidate.
        Assert.Contains(candidates, c => !c.Name.Contains("(", StringComparison.Ordinal));
    }

    [Fact]
    public void Generate_ModNameWithColon_SplitsIntoParts()
    {
        var candidates = NameCandidateGenerator.Generate("Sekiro: Seamless Mod", 6);

        Assert.Contains(candidates, c => c.Name.Equals("Sekiro", StringComparison.OrdinalIgnoreCase));
        Assert.Contains(candidates, c => c.Name.Contains("Seamless Mod", StringComparison.OrdinalIgnoreCase));
    }

    [Fact]
    public void Generate_HexFolderName_ProducesWindowsButNoGarbageExpansion()
    {
        // A folder named like a version hash still yields 1..3 word windows of the raw text.
        var candidates = NameCandidateGenerator.Generate("version-1a2b3c4d", 6);

        Assert.NotEmpty(candidates);
        Assert.All(candidates, c => Assert.NotEqual("", c.Name.Trim()));
        Assert.True(candidates.Count <= 6, $"max 6 candidates, got {candidates.Count}");
    }

    [Fact]
    public void Generate_MaxSixCandidates_AndOrdered()
    {
        var candidates = NameCandidateGenerator.Generate("Super Long Game Name Deluxe Edition Repack [CODEX]", 6);

        Assert.True(candidates.Count <= 6);
        // First candidate is the full cleaned name (brackets kept); a bracket-less
        // variant must exist right after it, per the candidate chain spec.
        Assert.Equal("Super Long Game Name Deluxe Edition Repack [CODEX]",
                     candidates[0].Name, ignoreCase: true);
        Assert.Contains(candidates, c => !c.Name.Contains("[", StringComparison.Ordinal));
    }

    [Fact]
    public void Generate_ConsecutiveWindows_SkipNoWord()
    {
        var candidates = NameCandidateGenerator.Generate("Great Another Game", 6)
            .Select(c => c.Name.ToLowerInvariant())
            .ToList();

        Assert.Contains("great another game", candidates);
        Assert.Contains("great another", candidates);
        Assert.Contains("great", candidates);
    }

    [Fact]
    public void TitleSanity_RejectsJunkNames()
    {
        Assert.False(TitleSanity.IsSaneName("version-a1b2c3d4e5"));
        Assert.False(TitleSanity.IsSaneName("3f2504e0-4f89-11d3-9a0c-0305e82c3301"));
        Assert.False(TitleSanity.IsSaneName("a1b2c3d4e5f6"));
        Assert.False(TitleSanity.IsSaneName("123456"));
        Assert.False(TitleSanity.IsSaneName("game"));
        Assert.False(TitleSanity.IsSaneName("win64"));
        Assert.False(TitleSanity.IsSaneName(""));
        Assert.False(TitleSanity.IsSaneName(null));
    }

    [Fact]
    public void TitleSanity_AcceptsRealTitles()
    {
        Assert.True(TitleSanity.IsSaneName("ELDEN RING"));
        Assert.True(TitleSanity.IsSaneName("Hollow Knight"));
        Assert.True(TitleSanity.IsSaneName("Cyberpunk 2077"));
    }

    [Fact]
    public void FirstSane_ClimbsToFirstSaneCandidate()
    {
        string? picked = TitleSanity.FirstSane(
            "version-1a2b3c", // version hash
            "game",           // generic
            "Hollow Knight",  // first sane
            "whatever");

        Assert.Equal("Hollow Knight", picked);
    }
}
