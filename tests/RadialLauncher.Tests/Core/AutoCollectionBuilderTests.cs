using System;
using System.Collections.Generic;
using System.Linq;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Wheel;
using Xunit;

namespace RadialLauncher.Tests.Core;

public class AutoCollectionBuilderTests
{
    [Fact]
    public void BuildCollections_AlwaysIncludesAllGames()
    {
        var items = new List<ItemConfig>
        {
            new ItemConfig { UniqueId = "1", Label = "Game 1" }
        };

        var collections = AutoCollectionBuilder.BuildCollections(items, _ => false, _ => null);

        Assert.Contains(collections, c => c.Name == "All Games");
        Assert.Single(collections[0].Items);
    }

    [Fact]
    public void BuildCollections_Favorites_IncludedOnlyWhenPinnedGamesExist()
    {
        var items = new List<ItemConfig>
        {
            new ItemConfig { UniqueId = "1", Label = "Game 1" },
            new ItemConfig { UniqueId = "2", Label = "Game 2" }
        };

        // None pinned
        var c1 = AutoCollectionBuilder.BuildCollections(items, _ => false, _ => null);
        Assert.DoesNotContain(c1, c => c.Name == "Favorites");

        // Game 1 pinned
        var c2 = AutoCollectionBuilder.BuildCollections(items, id => id == "1", _ => null);
        var fav = c2.FirstOrDefault(c => c.Name == "Favorites");
        Assert.NotNull(fav);
        Assert.Single(fav.Items);
        Assert.Equal("1", fav.Items[0].UniqueId);
    }

    [Fact]
    public void BuildCollections_Recent_IncludedOnlyWhenPlayedGamesExist()
    {
        var now = DateTime.UtcNow;
        var items = new List<ItemConfig>
        {
            new ItemConfig { UniqueId = "1", Label = "Game 1" },
            new ItemConfig { UniqueId = "2", Label = "Game 2" }
        };

        // None played
        var c1 = AutoCollectionBuilder.BuildCollections(items, _ => false, _ => null);
        Assert.DoesNotContain(c1, c => c.Name == "Recent");

        // Game 2 played
        var c2 = AutoCollectionBuilder.BuildCollections(items, _ => false, id => id == "2" ? now : null);
        var recent = c2.FirstOrDefault(c => c.Name == "Recent");
        Assert.NotNull(recent);
        Assert.Single(recent.Items);
        Assert.Equal("2", recent.Items[0].UniqueId);
    }

    [Fact]
    public void BuildCollections_Genre_IncludesOnlyWhen3OrMoreGames()
    {
        var items = new List<ItemConfig>
        {
            new ItemConfig { UniqueId = "1", Label = "Elden Ring", Genre = "RPG / Action" },
            new ItemConfig { UniqueId = "2", Label = "Dark Souls", Genre = "RPG / Dark Fantasy" },
            new ItemConfig { UniqueId = "3", Label = "Bloodborne", Genre = "RPG / Gothic" },
            new ItemConfig { UniqueId = "4", Label = "Resident Evil", Genre = "Horror" },
            new ItemConfig { UniqueId = "5", Label = "Silent Hill", Genre = "Horror" }
        };

        var collections = AutoCollectionBuilder.BuildCollections(items, _ => false, _ => null);

        // RPG has 3 games (Elden Ring, Dark Souls, Bloodborne) -> Should be included!
        Assert.Contains(collections, c => c.Name == "RPG");

        // Horror has only 2 games (Resident Evil, Silent Hill) -> Must NOT be included!
        Assert.DoesNotContain(collections, c => c.Name == "Horror");
    }

    [Fact]
    public void BuildCollections_BySource_CreatesSourceCollections()
    {
        var items = new List<ItemConfig>
        {
            new ItemConfig { UniqueId = "1", Label = "Steam Game", Source = "Steam" },
            new ItemConfig { UniqueId = "2", Label = "Epic Game", Source = "Epic" }
        };

        var collections = AutoCollectionBuilder.BuildCollections(items, _ => false, _ => null);

        Assert.Contains(collections, c => c.Name == "Steam");
        Assert.Contains(collections, c => c.Name == "Epic");
    }
}
