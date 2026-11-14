using System;
using System.Text.Json;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class MediaPrivacyTests
{
    [Fact]
    public void MaskSecret_ShowsOnlyLastFourCharacters()
    {
        Assert.Equal("****abcd", AppSettings.MaskSecret("a1b2c3d4abcd"));
        Assert.Equal("****", AppSettings.MaskSecret("abc"));       // too short: nothing shown
        Assert.Equal("(empty)", AppSettings.MaskSecret(""));
        Assert.Equal("(empty)", AppSettings.MaskSecret(null));
        Assert.Equal("(empty)", AppSettings.MaskSecret("    "));
    }

    [Fact]
    public void MaskSecret_NeverReturnsTheFullValue()
    {
        string secret = "super-long-secret-value-9999";
        string masked = AppSettings.MaskSecret(secret);

        Assert.DoesNotContain("super-long", masked);
        Assert.True(masked.Length <= 8);
    }

    [Fact]
    public void Settings_Serialization_NeverWritesPlaintextSecrets()
    {
        var settings = new AppSettings
        {
            IgdbClientId = "publicclientid",
            IgdbClientSecret = "PLAINTEXT_SECRET_SHOULD_NOT_LEAK",
            SteamGridDbApiKey = "PLAINTEXT_KEY_SHOULD_NOT_LEAK",
            MediaProxyUrl = "https://proxy.example.workers.dev/"
        };

        string json = JsonSerializer.Serialize(settings);

        Assert.DoesNotContain("PLAINTEXT_SECRET_SHOULD_NOT_LEAK", json);
        Assert.DoesNotContain("PLAINTEXT_KEY_SHOULD_NOT_LEAK", json);
        // Client id is not secret, proxy URL is not secret.
        Assert.Contains("publicclientid", json);
        Assert.Contains("proxy.example.workers.dev", json);
    }

    [Fact]
    public void Settings_ClearingSecrets_SurvivesRoundtrip()
    {
        // User intentionally cleared the secret: it must stay empty (not revert to default).
        var settings = new AppSettings
        {
            IgdbCredentialsConfigured = true,
            IgdbClientId = "some_client_id",
            IgdbClientSecret = "",           // user cleared it
            SteamGridDbKeyConfigured = true,
            SteamGridDbApiKey = ""
        };

        string json = JsonSerializer.Serialize(settings);
        var reloaded = JsonSerializer.Deserialize<AppSettings>(json);

        Assert.NotNull(reloaded);
        Assert.True(reloaded!.IgdbCredentialsConfigured);
        Assert.True(reloaded.SteamGridDbKeyConfigured);
        // Defaults must NOT override an explicit user choice to clear.
        if (!string.IsNullOrEmpty(AppSettings.DefaultIgdbClientSecret))
        {
            Assert.NotEqual(AppSettings.DefaultIgdbClientSecret, reloaded.IgdbClientSecret);
        }
        Assert.True(string.IsNullOrEmpty(reloaded.IgdbClientSecret) ||
                    reloaded.IgdbClientSecret.Length == 0,
                    $"cleared secret should stay empty, was '{reloaded.IgdbClientSecret}'");
    }

    [Fact]
    public void Settings_UnconfiguredSecrets_FallBackToDefaults()
    {
        var settings = JsonSerializer.Deserialize<AppSettings>("{}");
        Assert.NotNull(settings);

        AppSettings.ApplyDefaults(settings!);

        Assert.Equal(AppSettings.DefaultIgdbClientId, settings!.IgdbClientId);
        Assert.Equal(AppSettings.DefaultIgdbClientSecret, settings.IgdbClientSecret);
        Assert.Equal(AppSettings.DefaultSteamGridDbApiKey, settings.SteamGridDbApiKey);
    }

    [Fact]
    public void Settings_ConfiguredThenCleared_StaysEmptyNotDefault()
    {
        var settings = JsonSerializer.Deserialize<AppSettings>("{}");
        settings!.IgdbCredentialsConfigured = true;
        settings.IgdbClientSecret = ""; // user cleared it

        AppSettings.ApplyDefaults(settings);

        Assert.Equal("", settings.IgdbClientSecret);
    }

    [Fact]
    public void TestConnection_Classification_MapsKnownStatuses()
    {
        Assert.Equal("invalid key (401)", IgdbMediaService.ClassifyHttpStatus(401, "x"));
        Assert.Equal("invalid key (403)", IgdbMediaService.ClassifyHttpStatus(403, "x"));
        Assert.Equal("rate limited (429)", IgdbMediaService.ClassifyHttpStatus(429, "x"));
        Assert.Contains("500", IgdbMediaService.ClassifyHttpStatus(500, "HTTP 500"));
    }
}
