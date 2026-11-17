using System;
using System.Collections.Generic;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Wheel;
using Xunit;

namespace RadialLauncher.Tests.Core;

public class GameSorterTests
{
    [Fact]
    public void Sort_PinnedComesFirst_ThenLastPlayed_ThenName()
    {
        var now = DateTime.UtcNow;

        var gameA = new ItemConfig { UniqueId = "A", Label = "Apex Legends" };
        var gameB = new ItemConfig { UniqueId = "B", Label = "Bloodborne" };
        var gameC = new ItemConfig { UniqueId = "C", Label = "Cyberpunk 2077" };
        var gameD = new ItemConfig { UniqueId = "D", Label = "Dark Souls" };

        var items = new List<ItemConfig> { gameA, gameB, gameC, gameD };

        // gameC is pinned
        var pinned = new HashSet<string> { "C" };

        // gameA played 1 hour ago, gameD played 2 days ago, others never played
        var lastPlayed = new Dictionary<string, DateTime?>
        {
            ["A"] = now.AddHours(-1),
            ["D"] = now.AddDays(-2)
        };

        var sorted = GameSorter.Sort(
            items,
            id => id != null && pinned.Contains(id),
            id => id != null && lastPlayed.TryGetValue(id, out var dt) ? dt : null);

        // Expected order:
        // 1. gameC (Pinned)
        // 2. gameA (Played 1h ago)
        // 3. gameD (Played 2d ago)
        // 4. gameB (Never played, alphabetical 'B')
        Assert.Equal("C", sorted[0].UniqueId);
        Assert.Equal("A", sorted[1].UniqueId);
        Assert.Equal("D", sorted[2].UniqueId);
        Assert.Equal("B", sorted[3].UniqueId);
    }

    [Fact]
    public void Sort_MultiplePinned_OrderedByLastPlayedThenAlphabetical()
    {
        var now = DateTime.UtcNow;

        var gameP1 = new ItemConfig { UniqueId = "P1", Label = "Zelda" };
        var gameP2 = new ItemConfig { UniqueId = "P2", Label = "Mario" };

        var items = new List<ItemConfig> { gameP1, gameP2 };
        var pinned = new HashSet<string> { "P1", "P2" };

        // Both pinned, P1 played recently
        var sorted = GameSorter.Sort(
            items,
            id => true,
            id => id == "P1" ? now.AddHours(-1) : null);

        Assert.Equal("P1", sorted[0].UniqueId);
        Assert.Equal("P2", sorted[1].UniqueId);
    }
}
