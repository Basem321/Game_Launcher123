using System;
using System.IO;
using RadialLauncher.Infrastructure.Storage;
using Xunit;

namespace RadialLauncher.Tests.Infrastructure;

public class PinnedStoreTests : IDisposable
{
    private readonly string _tempFile;

    public PinnedStoreTests()
    {
        _tempFile = Path.Combine(Path.GetTempPath(), "pins_test_" + Guid.NewGuid().ToString("N") + ".json");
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
    public void PinAndUnpin_UpdatesStateCorrectly()
    {
        var store = new PinnedStore(_tempFile);
        Assert.False(store.IsPinned("game1"));

        store.Pin("game1");
        Assert.True(store.IsPinned("game1"));

        store.Unpin("game1");
        Assert.False(store.IsPinned("game1"));
    }

    [Fact]
    public void TogglePin_FlipsState()
    {
        var store = new PinnedStore(_tempFile);

        bool state1 = store.TogglePin("game2");
        Assert.True(state1);
        Assert.True(store.IsPinned("game2"));

        bool state2 = store.TogglePin("game2");
        Assert.False(state2);
        Assert.False(store.IsPinned("game2"));
    }

    [Fact]
    public void Persistence_LoadsPinnedDataFromDisk()
    {
        var store1 = new PinnedStore(_tempFile);
        store1.Pin("game_persisted_1");
        store1.Pin("game_persisted_2");

        var store2 = new PinnedStore(_tempFile);
        Assert.True(store2.IsPinned("game_persisted_1"));
        Assert.True(store2.IsPinned("game_persisted_2"));
        Assert.False(store2.IsPinned("game_persisted_3"));
    }
}
