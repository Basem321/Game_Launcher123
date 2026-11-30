using System;
using System.IO;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.Tests.Infrastructure;

public sealed class AppSettingsPathTests
{
    [Fact]
    public void SaveAndLoadUseInjectedAppDataDirectory()
    {
        string root = Path.Combine(Path.GetTempPath(), "RadialLauncherSettingsTests", Guid.NewGuid().ToString("N"));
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
}
