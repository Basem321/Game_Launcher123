using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Tests;

public class VdfParserTests
{
    [Fact]
    public void ParsesSimpleKeyValue()
    {
        var vdf = "\"AppState\"\n{\n\t\"appid\"\t\t\"480\"\n\t\"name\"\t\t\"Spacewar\"\n}";
        var root = VdfParser.Parse(vdf);

        var appState = VdfParser.GetSection(root, "AppState");
        Assert.NotNull(appState);

        var appId = VdfParser.GetString(appState, "appid");
        var name = VdfParser.GetString(appState, "name");

        Assert.Equal("480", appId);
        Assert.Equal("Spacewar", name);
    }

    [Fact]
    public void ParsesNestedSections()
    {
        var vdf = @"
""libraryfolders""
{
    ""0""
    {
        ""path"" ""C:\\Steam""
        ""apps""
        {
            ""228980"" ""100""
            ""480"" ""200""
        }
    }
    ""1""
    {
        ""path"" ""D:\\SteamLibrary""
    }
}";
        var root = VdfParser.Parse(vdf);
        var lf = VdfParser.GetSection(root, "libraryfolders");
        Assert.NotNull(lf);

        var zero = VdfParser.GetSection(lf, "0");
        Assert.NotNull(zero);
        Assert.Equal(@"C:\Steam", VdfParser.GetString(zero, "path"));

        var apps = VdfParser.GetSection(zero, "apps");
        Assert.NotNull(apps);
        Assert.Equal("100", VdfParser.GetString(apps, "228980"));

        var one = VdfParser.GetSection(lf, "1");
        Assert.NotNull(one);
        Assert.Equal(@"D:\SteamLibrary", VdfParser.GetString(one, "path"));
    }

    [Fact]
    public void HandlesCommentsAndWhitespace()
    {
        var vdf = @"
// This is a test comment
""AppState""
{
    // Inner comment
    ""appid"" ""12345""
    ""name"" ""My Cool Game"" // inline comment
}
";
        var root = VdfParser.Parse(vdf);
        var appState = VdfParser.GetSection(root, "AppState");
        Assert.NotNull(appState);
        Assert.Equal("12345", VdfParser.GetString(appState, "appid"));
        Assert.Equal("My Cool Game", VdfParser.GetString(appState, "name"));
    }

    [Fact]
    public void HandlesEmptyOrNull()
    {
        var empty = VdfParser.Parse("");
        Assert.NotNull(empty);
        Assert.Empty(empty);

        var nullResult = VdfParser.Parse(null);
        Assert.NotNull(nullResult);
        Assert.Empty(nullResult);
    }
}

