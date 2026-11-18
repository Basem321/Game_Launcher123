using System.Text.Json;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public class SliceArtworkSettingsTests
{
    [Fact]
    public void SlideArtwork_DefaultsToTrue()
    {
        var settings = new AppSettings();
        Assert.True(settings.SlideArtwork);
    }

    [Fact]
    public void SlideArtwork_RoundtripsThroughJson()
    {
        var settings = new AppSettings { SlideArtwork = false };
        string json = JsonSerializer.Serialize(settings);

        Assert.Contains("\"SlideArtwork\":false", json);

        var loaded = JsonSerializer.Deserialize<AppSettings>(json);
        Assert.NotNull(loaded);
        Assert.False(loaded.SlideArtwork);
    }
}
