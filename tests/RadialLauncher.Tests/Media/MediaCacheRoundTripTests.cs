#nullable enable
using System.Collections.Generic;
using System.IO;
using System.Text.Json;
using RadialLauncher.Core.Models;
using Xunit;

namespace RadialLauncher.Tests.Media;

public sealed class MediaCacheRoundTripTests
{
    [Fact]
    public void SharedMediaCacheFixtureRoundTripsInCSharp()
    {
        string dir = AppContext.BaseDirectory;
        string? fixturePath = null;
        for (int i = 0; i < 8; i++)
        {
            string candidate = Path.Combine(dir, "tests", "fixtures", "media_cache_roundtrip.json");
            if (File.Exists(candidate))
            {
                fixturePath = candidate;
                break;
            }
            dir = Directory.GetParent(dir)!.FullName;
        }
        Assert.NotNull(fixturePath);

        using var doc = JsonDocument.Parse(File.ReadAllText(fixturePath!));
        var root = doc.RootElement;

        var media = JsonSerializer.Deserialize<Dictionary<string, GameMediaInfo>>(
            root.GetProperty("mediaCache").GetRawText())!;
        Assert.Equal("100001", media["GameOne"].AppId);
        Assert.Equal("Steam", media["GameOne"].ImageSource);

        var overrides = JsonSerializer.Deserialize<Dictionary<string, OverrideEntry>>(
            root.GetProperty("overrides").GetRawText())!;
        Assert.Equal("200002", overrides["FolderScan_GameOne"].IgdbGameId);

        var resolutions = JsonSerializer.Deserialize<Dictionary<string, CachedResolution>>(
            root.GetProperty("resolutionCache").GetRawText())!;
        Assert.Equal("100001", resolutions["FolderScan_GameOne"].AppId);
    }
}
