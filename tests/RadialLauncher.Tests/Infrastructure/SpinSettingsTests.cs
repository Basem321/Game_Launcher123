using System.Text.Json;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public class SpinSettingsTests
{
    [Fact]
    public void SpinEnabled_DefaultsToTrue()
    {
        var settings = new AppSettings();
        Assert.True(settings.SpinEnabled);
    }

    [Fact]
    public void SpinEnabled_RoundtripsThroughJson()
    {
        var settings = new AppSettings { SpinEnabled = false };
        string json = JsonSerializer.Serialize(settings);

        Assert.Contains("\"SpinEnabled\":false", json);

        var loaded = JsonSerializer.Deserialize<AppSettings>(json);
        Assert.NotNull(loaded);
        Assert.False(loaded.SpinEnabled);
    }

    [Fact]
    public void MascotAnimationEnabled_DefaultsOnForLegacySettings()
    {
        var legacy = JsonSerializer.Deserialize<AppSettings>("{}");

        Assert.True(legacy!.MascotAnimationEnabled);
    }

    [Fact]
    public void MascotAnimationEnabled_RoundtripsThroughJson()
    {
        var settings = new AppSettings { MascotAnimationEnabled = false };
        string json = JsonSerializer.Serialize(settings);

        Assert.Contains("\"MascotAnimationEnabled\":false", json);
        Assert.False(JsonSerializer.Deserialize<AppSettings>(json)!.MascotAnimationEnabled);
    }
}
