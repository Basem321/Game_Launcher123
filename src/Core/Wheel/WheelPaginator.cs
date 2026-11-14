#nullable enable
using System;
using System.Collections.Generic;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Wheel;

/// <summary>Calculates wheel page distribution and slice batching.</summary>
public static class WheelPaginator
{
    public static List<List<ItemConfig>> SplitPages(List<ItemConfig> items, out int perPage)
    {
        if (items == null || items.Count == 0)
        {
            perPage = 0;
            return new List<List<ItemConfig>> { new List<ItemConfig>() };
        }

        perPage = items.Count <= 10 ? items.Count : 8;
        var pages = new List<List<ItemConfig>>();
        for (int i = 0; i < items.Count; i += perPage)
        {
            int count = Math.Min(perPage, items.Count - i);
            pages.Add(items.GetRange(i, count));
        }

        if (pages.Count == 0) pages.Add(new List<ItemConfig>());
        return pages;
    }
}
