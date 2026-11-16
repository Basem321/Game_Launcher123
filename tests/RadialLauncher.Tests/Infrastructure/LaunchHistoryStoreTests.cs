using System;
using System.IO;
using RadialLauncher.Infrastructure.Storage;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public class LaunchHistoryStoreTests : IDisposable
{
    private readonly string _tempFile;

    public LaunchHistoryStoreTests()
    {
        _tempFile = Path.Combine(Path.GetTempPath(), "launch_history_test_" + Guid.NewGuid().ToString("N") + ".json");
    }

    public void Dispose()
    {
        try
        {
            if (File.Exists(_tempFile)) File.Delete(_tempFile);
            if (File.Exists(_tempFile + ".tmp")) File.Delete(_tempFile + ".tmp");
        }
        catch { }
    }

    [Fact]
    public void RecordLaunch_CreatesAndIncrementsLaunchCount()
    {
        var store = new LaunchHistoryStore(_tempFile);

        store.RecordLaunch("game_elden_ring");
        var entry1 = store.Get("game_elden_ring");
        Assert.NotNull(entry1);
        Assert.Equal(1, entry1.LaunchCount);
        Assert.NotNull(entry1.LastLaunchedUtc);

        store.RecordLaunch("game_elden_ring");
        var entry2 = store.Get("game_elden_ring");
        Assert.NotNull(entry2);
        Assert.Equal(2, entry2.LaunchCount);
    }

    [Fact]
    public void AddMinutes_AccumulatesPlaytimeMinutes()
    {
        var store = new LaunchHistoryStore(_tempFile);

        store.AddMinutes("game_bloodborne", 30.5);
        store.AddMinutes("game_bloodborne", 15.0);

        var entry = store.Get("game_bloodborne");
        Assert.NotNull(entry);
        Assert.Equal(45.5, entry.Minutes);
    }

    [Fact]
    public void Persistence_LoadsDataSavedByPreviousInstance()
    {
        var store1 = new LaunchHistoryStore(_tempFile);
        store1.RecordLaunch("game_persisted");
        store1.AddMinutes("game_persisted", 120);

        var store2 = new LaunchHistoryStore(_tempFile);
        var entry = store2.Get("game_persisted");
        Assert.NotNull(entry);
        Assert.Equal(1, entry.LaunchCount);
        Assert.Equal(120, entry.Minutes);
    }
}
