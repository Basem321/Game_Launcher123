using System;
using System.IO;
using System.Text.Json;
using RadialLauncher;
using Xunit;

namespace RadialLauncher.Tests;

public class SecurityAndCacheTests
{
    [Fact]
    public void AppSettings_DpapiEncryption_RoundtripsSuccessfully()
    {
        string secret = "my_super_secret_twitch_token_12345!@#";
        string encrypted = AppSettings.ProtectString(secret);

        Assert.NotEmpty(encrypted);
        Assert.NotEqual(secret, encrypted);
        Assert.StartsWith("dpapi:v1:", encrypted, StringComparison.Ordinal);

        string decrypted = AppSettings.UnprotectString(encrypted);
        Assert.Equal(secret, decrypted);
    }

    [Fact]
    public void AppSettings_UnprotectDoesNotReturnMalformedCiphertextAsPlaintext()
    {
        Assert.Throws<System.Security.Cryptography.CryptographicException>(
            () => AppSettings.UnprotectString("dpapi:v1:not-base64"));
    }

    [Fact]
    public void AppSettings_MediaProxyAcceptsOnlyHttpSchemes()
    {
        Assert.True(new AppSettings { MediaProxyUrl = "https://proxy.example" }.HasMediaProxy);
        Assert.False(new AppSettings { MediaProxyUrl = "file:///tmp/proxy" }.HasMediaProxy);
        Assert.False(new AppSettings { MediaProxyUrl = "javascript:alert(1)" }.HasMediaProxy);
    }

    [Fact]
    public void AppSettings_LoadsLegacyPlaintextSecret_Gracefully()
    {
        // BUG-18: Backward compatibility with unencrypted older settings.json
        string json = """
        {
          "IgdbClientId": "test_client_id_123",
          "IgdbClientSecret": "plaintext_secret_456"
        }
        """;

        var settings = JsonSerializer.Deserialize<AppSettings>(json);
        Assert.NotNull(settings);
        Assert.Equal("test_client_id_123", settings.IgdbClientId);
        Assert.Equal("plaintext_secret_456", settings.IgdbClientSecret);
    }

    [Fact]
    public void SanitizeFileName_StripsInvalidWindowsCharacters()
    {
        // BUG-14: Windows forbidden characters :, ?, /, *, ", <, >, |
        string invalidName = "Game: The Quest / Chapter 1 *Special Edition*? <v1.0> | \"Director's Cut\"";
        string sanitized = SteamMediaService.SanitizeFileName(invalidName);

        Assert.DoesNotContain(":", sanitized);
        Assert.DoesNotContain("?", sanitized);
        Assert.DoesNotContain("/", sanitized);
        Assert.DoesNotContain("*", sanitized);
        Assert.DoesNotContain("\"", sanitized);
        Assert.DoesNotContain("<", sanitized);
        Assert.DoesNotContain(">", sanitized);
        Assert.DoesNotContain("|", sanitized);

        // Reserved Windows names
        Assert.NotEqual("CON", SteamMediaService.SanitizeFileName("CON"));
        Assert.NotEqual("PRN", SteamMediaService.SanitizeFileName("PRN"));
        Assert.NotEqual("AUX", SteamMediaService.SanitizeFileName("AUX"));
        Assert.NotEqual("NUL", SteamMediaService.SanitizeFileName("NUL"));
    }
}

