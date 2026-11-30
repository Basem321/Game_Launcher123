using System.Reflection;
using RadialLauncher.Discovery.Providers;

namespace RadialLauncher.Tests.Discovery;

public sealed class FolderScanExclusionTests
{
    [Theory]
    [InlineData("Windows", true)]
    [InlineData("System32", true)]
    [InlineData("Games", false)]
    [InlineData("RadialLauncher", true)]
    [InlineData("RadialLauncherArchive", true)]
    [InlineData("RadialLauncher-fixed2", true)]
    public void DirectoryFixturesMatchCurrentExclusionRules(string name, bool expected)
    {
        var method = typeof(FolderScanProvider).GetMethod(
            "IsExcludedDir", BindingFlags.NonPublic | BindingFlags.Static);

        Assert.NotNull(method);
        Assert.Equal(expected, method!.Invoke(null, new object[] { name }));
    }
}
