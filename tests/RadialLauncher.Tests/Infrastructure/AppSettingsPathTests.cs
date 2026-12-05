#nullable enable
using System;
using System.IO;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.Tests.Infrastructure;

public sealed class AppSettingsPathTests
{
    [Fact]
    public void SaveAndLoadUseInjectedAppDataDirectory()
    {
        string root = TestSandbox.CreateDir("settings");
        var paths = new AppPaths(root, Path.Combine(root, "groups"));
        try
        {
            var settings = new AppSettings { SoundsEnabled = false, SoundVolume = 0.25 };

            Assert.True(settings.Save(paths));

            string settingsFile = Path.Combine(root, "settings.json");
            Assert.True(File.Exists(settingsFile));
            var loaded = AppSettings.Load(paths);
            Assert.False(loaded.SoundsEnabled);
            Assert.Equal(0.25, loaded.SoundVolume);
        }
        finally
        {
            if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public void LoadPreservesUnreadableSettingsBeforeReturningDefaults()
    {
        string root = TestSandbox.CreateDir("settings-corrupt");
        Directory.CreateDirectory(root);
        var paths = new AppPaths(root, Path.Combine(root, "groups"));
        const string invalidJson = "{ this is not valid settings JSON";
        try
        {
            string settingsFile = Path.Combine(root, "settings.json");
            File.WriteAllText(settingsFile, invalidJson);

            _ = AppSettings.Load(paths);

            Assert.Equal(invalidJson, File.ReadAllText(settingsFile));
            string backup = Assert.Single(Directory.GetFiles(root, "settings.json.corrupt-*.bak"));
            Assert.Equal(invalidJson, File.ReadAllText(backup));
        }
        finally
        {
            if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public void LoadMigratesLegacyKeysIntoDpapiSettingsAndRemovesPlaintextSource()
    {
        string root = TestSandbox.CreateDir("settings-keys-migration");
        Directory.CreateDirectory(root);
        var paths = new AppPaths(root, Path.Combine(root, "groups"));
        try
        {
            string keyFile = Path.Combine(root, "keys.json");
            File.WriteAllText(keyFile, """{"IgdbClientId":"fixture-id","IgdbClientSecret":"fixture-secret","SteamGridDbApiKey":"fixture-key"}""");

            var settings = AppSettings.Load(paths);

            Assert.Equal("fixture-id", settings.IgdbClientId);
            Assert.True(File.Exists(Path.Combine(root, "settings.json")));
            Assert.DoesNotContain("fixture-secret", File.ReadAllText(Path.Combine(root, "settings.json")));
            Assert.DoesNotContain("fixture-key", File.ReadAllText(Path.Combine(root, "settings.json")));
            Assert.False(File.Exists(keyFile));
        }
        finally
        {
            if (Directory.Exists(root)) Directory.Delete(root, recursive: true);
        }
    }

    [Fact]
    public void ResolveAppDataDirUsesDefaultWhenUnsetAndOverrideWhenSet()
    {
        string? prev = Environment.GetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR");
        try
        {
            Environment.SetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR", null);
            string expectedDefault = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher");
            Assert.Equal(expectedDefault, AppPaths.ResolveAppDataDir());

            string custom = TestSandbox.CreateDir("env-override");
            Environment.SetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR", custom);
            Assert.Equal(custom, AppPaths.ResolveAppDataDir());
            Assert.Equal(custom, new AppPaths().AppDataDir);
        }
        finally
        {
            Environment.SetEnvironmentVariable("RADIAL_LAUNCHER_DATA_DIR", prev);
        }
    }
}
