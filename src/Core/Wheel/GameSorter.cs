#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Wheel;

/// <summary>
/// Pure sorter that orders games: Pinned first, then by last played date (most recent first), then alphabetically by name.
/// </summary>
public static class GameSorter
{
    public static List<ItemConfig> Sort(
        IEnumerable<ItemConfig> items,
        Func<string?, bool> isPinned,
        Func<string?, DateTime?> getLastPlayedUtc)
    {
        if (items == null) return new List<ItemConfig>();

        return items
            .OrderByDescending(item => isPinned(item.UniqueId ?? item.Label))
            .ThenByDescending(item => getLastPlayedUtc(item.UniqueId ?? item.Label) ?? DateTime.MinValue)
            .ThenBy(item => item.Label ?? "", StringComparer.OrdinalIgnoreCase)
            .ToList();
    }
}
