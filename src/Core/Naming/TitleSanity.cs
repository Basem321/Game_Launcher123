#nullable enable
using System;
using System.Linq;
using System.Text.RegularExpressions;

namespace RadialLauncher.Discovery.Util;

/// <summary>
/// Rejects install-folder / executable artifacts as search titles: version-hash names,
/// GUIDs, bare hex strings, digit-only strings, and generic words (game, bin, win64...).
/// Callers climb to the next candidate (ProductName -> FileDescription -> parent folder)
/// when a name is not sane.
/// </summary>
public static class TitleSanity
{
    private static readonly Regex VersionHash = new(
        @"^\s*version[-_. ]*[0-9a-f]{6,}\s*$",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);

    private static readonly Regex GuidPattern = new(
        @"^\s*\{?\s*[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\s*\}?\s*$|" +
        @"^\s*\{?\s*[0-9a-f]{32}\s*\}?\s*$",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);

    private static readonly Regex BareHex = new(
        @"^\s*(0x)?[0-9a-f]{12,}\s*$",
        RegexOptions.IgnoreCase | RegexOptions.Compiled);

    private static readonly Regex DigitsOnly = new(@"^\s*[\d\s._+-]+\s*$", RegexOptions.Compiled);

    private static readonly HashSet<string> GenericWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "game", "bin", "win64", "win32", "x64", "x86", "release", "build", "dist",
        "launcher", "player", "client", "shipping", "demo", "test", "data", "app"
    };

    /// <summary>True when the string is a plausible game title for provider search.</summary>
    public static bool IsSaneName(string? name)
    {
        string value = (name ?? "").Trim();
        if (value.Length < 2 || value.Length > 120) return false;
        if (VersionHash.IsMatch(value) || GuidPattern.IsMatch(value) ||
            BareHex.IsMatch(value) || DigitsOnly.IsMatch(value))
            return false;

        foreach (string word in value.Split(' ', StringSplitOptions.RemoveEmptyEntries))
        {
            if (GenericWords.Contains(word.Trim('.', '_', '-')))
                return false;
        }
        return true;
    }

    /// <summary>Returns the first sane candidate, in given order.</summary>
    public static string? FirstSane(params string?[] candidates)
    {
        foreach (string? candidate in candidates)
        {
            if (IsSaneName(candidate)) return candidate!.Trim();
        }
        return null;
    }
}
