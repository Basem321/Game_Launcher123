#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace RadialLauncher.Discovery.Util;

public sealed record NameCandidate(string Name, bool Reduced, string Kind);

/// <summary>Creates a bounded, ordered set of safe search names from an installed title.</summary>
public static class NameCandidateGenerator
{
    private static readonly Regex Parenthetical = new(@"\(([^()]*)\)|\[([^\[\]]*)\]", RegexOptions.Compiled);
    private static readonly Regex Delimiter = new(@"\s*(?:\||:|\s+-\s+|\s+–\s+)\s*", RegexOptions.Compiled);
    private static readonly Regex Spaces = new(@"\s+", RegexOptions.Compiled);
    private static readonly object FilterLock = new();
    private static HashSet<string>? _noiseWords;

    public static IReadOnlyList<NameCandidate> Generate(string? rawName, int maxCandidates = 6)
    {
        if (string.IsNullOrWhiteSpace(rawName) || maxCandidates <= 0)
            return Array.Empty<NameCandidate>();

        string full = CleanSymbols(rawName);
        if (full.Length == 0) return Array.Empty<NameCandidate>();

        var result = new List<NameCandidate>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Add(string value, bool reduced, string kind)
        {
            string candidate = CleanSymbols(value).Trim(' ', '-', ':', '|', ',', ';');
            string normalized = NameNormalizer.Normalize(candidate);
            if (normalized.Length < 2 || !seen.Add(normalized)) return;
            result.Add(new NameCandidate(candidate, reduced, kind));
        }

        Add(full, false, "full");

        string withoutBrackets = CleanSymbols(Parenthetical.Replace(full, " "));
        if (!string.Equals(NameNormalizer.Normalize(full), NameNormalizer.Normalize(withoutBrackets), StringComparison.Ordinal))
            Add(withoutBrackets, false, "without parentheses");

        var roots = new List<(string Name, string Kind)> { (full, "full") };
        foreach (Match match in Parenthetical.Matches(full))
        {
            string inner = match.Groups[1].Success ? match.Groups[1].Value : match.Groups[2].Value;
            if (string.IsNullOrWhiteSpace(inner)) continue;
            Add(inner, false, "parenthetical content");
            roots.Add((CleanSymbols(inner), "parenthetical content"));
        }

        // Keep delimiter parts as full candidates, then derive filtered windows from every root.
        var parts = new List<(string Name, string Kind)>();
        foreach (var root in roots.ToArray())
        {
            foreach (string part in Delimiter.Split(root.Name))
            {
                string clean = CleanSymbols(part);
                if (clean.Length < 2) continue;
                parts.Add((clean, "separator part"));
                Add(clean, false, "separator part");
            }
        }

        HashSet<string> noiseWords = GetNoiseWords();
        foreach (var root in roots.Concat(parts))
        {
            string filtered = RemoveNoiseWords(root.Name, noiseWords);
            if (string.IsNullOrWhiteSpace(filtered)) continue;
            if (!string.Equals(NameNormalizer.Normalize(root.Name), NameNormalizer.Normalize(filtered), StringComparison.Ordinal))
                Add(filtered, true, "noise-filtered");

            string[] words = filtered.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            for (int windowSize = Math.Min(3, words.Length); windowSize >= 1; windowSize--)
            {
                for (int start = 0; start + windowSize <= words.Length; start++)
                {
                    Add(string.Join(' ', words.Skip(start).Take(windowSize)), true, "filtered consecutive window");
                    if (result.Count >= maxCandidates) return result.Take(maxCandidates).ToArray();
                }
            }
        }

        return result.Take(maxCandidates).ToArray();
    }

    private static string CleanSymbols(string value)
    {
        string cleaned = value.Replace("™", "").Replace("®", "").Replace("©", "")
            .Replace('_', ' ').Replace('.', ' ');
        return Spaces.Replace(cleaned, " ").Trim();
    }

    private static string RemoveNoiseWords(string value, HashSet<string> noiseWords)
    {
        string result = value;
        foreach (string word in noiseWords.OrderByDescending(w => w.Length))
        {
            string pattern = @"(?<![\p{L}\p{N}])" + Regex.Escape(word).Replace(@"\ ", @"\s+") + @"(?![\p{L}\p{N}])";
            result = Regex.Replace(result, pattern, " ", RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
        }
        return Spaces.Replace(result, " ").Trim(' ', '-', ':', '|', ',', ';');
    }

    private static HashSet<string> GetNoiseWords()
    {
        if (_noiseWords != null) return _noiseWords;
        lock (FilterLock)
        {
            if (_noiseWords != null) return _noiseWords;
            var words = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            try
            {
                string path = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "assets", "name_filters.json");
                if (!File.Exists(path)) path = Path.Combine(Directory.GetCurrentDirectory(), "assets", "name_filters.json");
                if (File.Exists(path))
                {
                    using var document = JsonDocument.Parse(File.ReadAllText(path));
                    if (document.RootElement.TryGetProperty("searchNoiseWords", out var items) && items.ValueKind == JsonValueKind.Array)
                    {
                        foreach (var item in items.EnumerateArray())
                        {
                            string? word = item.GetString();
                            if (!string.IsNullOrWhiteSpace(word)) words.Add(word.Trim());
                        }
                    }
                }
            }
            catch { }
            _noiseWords = words;
            return _noiseWords;
        }
    }
}
