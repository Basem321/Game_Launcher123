using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using RadialLauncher.Discovery;
using Xunit;

namespace RadialLauncher.Tests;

public sealed class GameDiscoveryWatcherTests
{
    [Fact]
    public void ReinitializingWatcherSetupDoesNotDuplicateTheSameDirectoryAndFilter()
    {
        string directory = Path.Combine(Path.GetTempPath(), $"RadialLauncher.Watcher.{System.Guid.NewGuid():N}");
        Directory.CreateDirectory(directory);
        var addWatcher = typeof(GameDiscoveryService).GetMethod(
            "AddWatcher", BindingFlags.NonPublic | BindingFlags.Static)!;
        var watchersField = typeof(GameDiscoveryService).GetField(
            "_watchers", BindingFlags.NonPublic | BindingFlags.Static)!;
        var watchers = (List<FileSystemWatcher>)watchersField.GetValue(null)!;
        int before = watchers.Count;

        try
        {
            addWatcher.Invoke(null, new object[] { directory, "*.radial-test" });
            addWatcher.Invoke(null, new object[] { directory, "*.radial-test" });

            Assert.Equal(before + 1, watchers.Count);
        }
        finally
        {
            foreach (var watcher in watchers.Where(watcher => watcher.Path == directory).ToArray())
            {
                watcher.Dispose();
                watchers.Remove(watcher);
            }
            Directory.Delete(directory, recursive: true);
        }
    }
}
