using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Tests;

public class NameNormalizerTests
{
    [Theory]
    [InlineData("Elden Ring™", "elden ring")]
    [InlineData("The Witcher 3: Wild Hunt - Game of the Year Edition", "the witcher 3 wild hunt")]
    [InlineData("Cyberpunk 2077® (Definitive Edition)", "cyberpunk 2077")]
    [InlineData("Dark Souls™: Remastered", "dark souls")]
    [InlineData("Hollow Knight", "hollow knight")]
    [InlineData("VALORANT", "valorant")]
    public void NormalizesGameNamesCorrectly(string input, string expected)
    {
        var actual = NameNormalizer.Normalize(input);
        Assert.Equal(expected, actual);
    }

    [Theory]
    [InlineData("The Witcher 3", "The Witcher 3: Game of the Year Edition", true)]
    [InlineData("Elden Ring™", "Elden Ring", true)]
    [InlineData("Cyberpunk 2077", "Cyberpunk 2077® Ultimate Edition", true)]
    [InlineData("Dark Souls 3", "Elden Ring", false)]
    public void IdentifiesSameGame(string a, string b, bool expected)
    {
        var actual = NameNormalizer.AreSameGame(a, b);
        Assert.Equal(expected, actual);
    }

    [Fact]
    public void CleanDisplayStripsSymbolsOnly()
    {
        var cleaned = NameNormalizer.CleanDisplay("Game Title™ ® ©");
        Assert.Equal("Game Title", cleaned);
    }
}

