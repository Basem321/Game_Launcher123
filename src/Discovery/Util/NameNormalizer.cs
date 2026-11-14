using System;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace RadialLauncher.Discovery.Util;

public static class NameNormalizer
{
    private static readonly string[] EditionWords =
    {
        "game of the year",
        "definitive edition",
        "complete edition",
        "enhanced edition",
        "ultimate edition",
        "deluxe edition",
        "premium edition",
        "standard edition",
        "goty edition",
        "collectors edition",
        "collector's edition",
        "edition",
        "goty",
        "remastered",
        "remaster",
        "deluxe",
        "definitive",
        "ultimate",
        "standard",
        "premium",
        "complete",
        "enhanced",
    };

    private static readonly Regex EditionRegex = new(
        $@"\b({string.Join("|", EditionWords.OrderByDescending(w => w.Length).Select(Regex.Escape))})\b",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);

    /// <summary>
    /// Normalize a game name for dedup comparison:
    /// lowercase, remove ™®©, remove edition words (whole words only), remove punctuation, collapse whitespace, trim.
    /// </summary>
    public static string Normalize(string name)
    {
        if (string.IsNullOrWhiteSpace(name))
            return string.Empty;

        // Lowercase
        var s = name.ToLowerInvariant();

        // Remove trademark/copyright symbols
        s = s.Replace("™", "").Replace("®", "").Replace("©", "");

        // Remove per-user suffixes such as "Game Player for account".
        var forIdx = s.IndexOf(" for ", StringComparison.OrdinalIgnoreCase);
        if (forIdx > 0)
            s = s.Substring(0, forIdx);

        // Remove edition-related words using word boundaries to avoid partial word destruction
        // (e.g. "Expedition 33" must not have "edition" removed!)
        s = EditionRegex.Replace(s, " ");

        // Remove punctuation (keep letters, digits, spaces)
        var sb = new StringBuilder(s.Length);
        foreach (var c in s)
        {
            if (char.IsLetterOrDigit(c) || c == ' ')
                sb.Append(c);
        }
        s = sb.ToString();

        // Collapse whitespace
        var parts = s.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var res = string.Join(" ", parts);
        if (!string.IsNullOrEmpty(res)) return res;

        // Fallback: keep all letters/digits if edition stripping removed everything
        var fb = new StringBuilder();
        foreach (var c in name.ToLowerInvariant())
            if (char.IsLetterOrDigit(c) || c == ' ') fb.Append(c);
        return string.Join(" ", fb.ToString().Split(' ', StringSplitOptions.RemoveEmptyEntries));
    }

    /// <summary>
    /// Check if two game names likely refer to the same game.
    /// </summary>
    public static bool AreSameGame(string a, string b)
    {
        if (string.IsNullOrWhiteSpace(a) || string.IsNullOrWhiteSpace(b))
            return false;

        var na = Normalize(a);
        var nb = Normalize(b);

        if (string.IsNullOrEmpty(na) || string.IsNullOrEmpty(nb))
            return false;

        return string.Equals(na, nb, StringComparison.Ordinal);
    }

    /// <summary>
    /// Clean a display name (remove ™®© but keep everything else readable).
    /// </summary>
    public static string CleanDisplay(string name)
    {
        if (string.IsNullOrWhiteSpace(name))
            return string.Empty;

        return name
            .Replace("™", "")
            .Replace("®", "")
            .Replace("©", "")
            .Trim();
    }
}
