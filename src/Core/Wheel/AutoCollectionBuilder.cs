#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Wheel;

/// <summary>
/// Represents an automatic grouping of games (e.g. All, Favorites, Recent, Source, Genre).
/// </summary>
public class GameCollection
{
    public string Name { get; set; } = "";
    public List<ItemConfig> Items { get; set; } = new();
}

/// <summary>
/// Pure builder for automatic game collections: All, Favorites, Recent, by Source, and by Genre (>= 3 games).
/// </summary>
public static class AutoCollectionBuilder
{
    public const int MinGenreGamesThreshold = 3;

    public static List<GameCollection> BuildCollections(
        IEnumerable<ItemConfig> allItems,
        Func<string?, bool> isPinned,
        Func<string?, DateTime?> getLastPlayedUtc)
    {
        var collections = new List<GameCollection>();
        if (allItems == null) return collections;

        var itemsList = allItems.ToList();
        if (itemsList.Count == 0) return collections;

        // 1. All Games (Master list sorted by Pinned -> Last Played -> Name)
        var allSorted = GameSorter.Sort(itemsList, isPinned, getLastPlayedUtc);
        collections.Add(new GameCollection
        {
            Name = "All Games",
            Items = allSorted
        });

        // 2. Favorites (pinned items)
        var favorites = itemsList
            .Where(item => isPinned(item.UniqueId ?? item.Label))
            .ToList();
        if (favorites.Count > 0)
        {
            collections.Add(new GameCollection
            {
                Name = "Favorites",
                Items = GameSorter.Sort(favorites, isPinned, getLastPlayedUtc)
            });
        }

        // 3. Recent (games with last played timestamp)
        var recent = itemsList
            .Where(item => getLastPlayedUtc(item.UniqueId ?? item.Label) != null)
            .OrderByDescending(item => getLastPlayedUtc(item.UniqueId ?? item.Label))
            .Take(16)
            .ToList();
        if (recent.Count > 0)
        {
            collections.Add(new GameCollection
            {
                Name = "Recent",
                Items = recent
            });
        }

        // 4. By Source (e.g. Steam, Epic, Xbox)
        var sourceGroups = itemsList
            .Where(item => !string.IsNullOrWhiteSpace(item.Source))
            .GroupBy(item => CleanSourceName(item.Source!))
            .OrderByDescending(g => g.Count())
            .ThenBy(g => g.Key, StringComparer.OrdinalIgnoreCase);

        foreach (var group in sourceGroups)
        {
            if (group.Count() >= 1)
            {
                collections.Add(new GameCollection
                {
                    Name = group.Key,
                    Items = GameSorter.Sort(group, isPinned, getLastPlayedUtc)
                });
            }
        }

        // 5. By Genre (only for genres with >= 3 games)
        var genreMap = new Dictionary<string, List<ItemConfig>>(StringComparer.OrdinalIgnoreCase);
        foreach (var item in itemsList)
        {
            if (string.IsNullOrWhiteSpace(item.Genre)) continue;

            var genres = item.Genre.Split(new[] { '/', ',', ';' }, StringSplitOptions.RemoveEmptyEntries);
            var seenForThisGame = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            foreach (var rawGenre in genres)
            {
                string cleanGenre = CleanGenreToken(rawGenre);
                if (cleanGenre.Length > 0 && seenForThisGame.Add(cleanGenre))
                {
                    if (!genreMap.TryGetValue(cleanGenre, out var list))
                    {
                        list = new List<ItemConfig>();
                        genreMap[cleanGenre] = list;
                    }
                    list.Add(item);
                }
            }
        }

        var qualifyingGenres = genreMap
            .Where(kvp => kvp.Value.Count >= MinGenreGamesThreshold)
            .OrderByDescending(kvp => kvp.Value.Count)
            .ThenBy(kvp => kvp.Key, StringComparer.OrdinalIgnoreCase);

        foreach (var kvp in qualifyingGenres)
        {
            collections.Add(new GameCollection
            {
                Name = kvp.Key,
                Items = GameSorter.Sort(kvp.Value, isPinned, getLastPlayedUtc)
            });
        }

        return collections;
    }

    private static string CleanSourceName(string rawSource)
    {
        string s = rawSource.Trim();
        if (s.Equals("FolderScan", StringComparison.OrdinalIgnoreCase)) return "Local";
        return s;
    }

    private static string CleanGenreToken(string rawGenre)
    {
        string s = rawGenre.Trim();
        // Remove parenthetical abbreviations e.g. "Role-playing (RPG)" -> "RPG" or "Role-playing"
        if (s.Contains("(RPG)", StringComparison.OrdinalIgnoreCase)) return "RPG";
        int parenIdx = s.IndexOf('(');
        if (parenIdx > 0) s = s.Substring(0, parenIdx).Trim();
        return s;
    }
}
