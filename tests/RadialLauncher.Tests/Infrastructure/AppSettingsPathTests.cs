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
