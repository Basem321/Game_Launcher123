#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;

namespace RadialLauncher.Core.Naming;

/// <summary>Shared, conservative rules for filtering helper executables and choosing a game binary.</summary>
public static class ExecutableClassifier
{
    public static bool IsHelperExecutable(string? exePath)
    {
        if (string.IsNullOrWhiteSpace(exePath)) return true;

        string stem = GetStem(exePath);
        if (stem.Length == 0) return true;

        return stem.StartsWith("unins", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("uninstall", StringComparison.OrdinalIgnoreCase) ||
               stem.Contains("crashhandler", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("crashreport", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("bugreport", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("crashpad", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("vcredist", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("easyanticheat", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("battleye", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("beservice", StringComparison.OrdinalIgnoreCase) ||
               stem.StartsWith("belauncher", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("dxsetup", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("dxwebsetup", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("setup", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("setup", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("install", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("installer", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("touchup", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("cleanup", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("quicksfv", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("language selector", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("langselector", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("repair", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("updater", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("updater", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("patcher", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("patcher", StringComparison.OrdinalIgnoreCase) ||
               stem.Equals("helper", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("_helper", StringComparison.OrdinalIgnoreCase) ||
               stem.EndsWith("-helper", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// Selects deterministically, preferring shipping binaries, a folder-name match,
    /// non-launcher binaries, larger files, then ordinal path order.
    /// </summary>
    public static string? SelectPrimaryExecutable(
        IEnumerable<string> candidates,
        string? preferredName = null,
        Func<string, long>? sizeProvider = null)
    {
        if (candidates is null) return null;

        string normalizedName = Normalize(preferredName ?? string.Empty);
        return candidates
            .Where(path => !string.IsNullOrWhiteSpace(path) && !IsHelperExecutable(path))
            .Distinct(StringComparer.OrdinalIgnoreCase)
            .Select(path => new
            {
                Path = path,
                Shipping = IsShippingBinary(path),
                NameMatch = MatchesPreferredName(path, normalizedName),
                Launcher = GetStem(path).Contains("launcher", StringComparison.OrdinalIgnoreCase),
                Size = SafeSize(sizeProvider, path),
            })
            .OrderByDescending(item => item.Shipping)
            .ThenByDescending(item => item.NameMatch)
            .ThenBy(item => item.Launcher)
            .ThenByDescending(item => item.Size)
            .ThenBy(item => item.Path, StringComparer.OrdinalIgnoreCase)
            .ThenBy(item => item.Path, StringComparer.Ordinal)
            .Select(item => item.Path)
            .FirstOrDefault();
    }

    private static bool IsShippingBinary(string path)
    {
        string normalizedPath = path.Replace('/', '\\');
        string stem = GetStem(path);
        bool shippingName = stem.EndsWith("-Win64-Shipping", StringComparison.OrdinalIgnoreCase) ||
                            stem.EndsWith("-Shipping", StringComparison.OrdinalIgnoreCase);
        return shippingName && normalizedPath.Contains("\\Binaries\\Win64\\", StringComparison.OrdinalIgnoreCase);
    }

    private static bool MatchesPreferredName(string path, string normalizedName)
    {
        if (normalizedName.Length == 0) return false;
        string normalizedStem = Normalize(GetStem(path));
        return normalizedStem.Equals(normalizedName, StringComparison.Ordinal) ||
               normalizedStem.StartsWith(normalizedName, StringComparison.Ordinal);
    }

    private static string GetStem(string path)
    {
        int separator = Math.Max(path.LastIndexOf('/'), path.LastIndexOf('\\'));
        string fileName = path[(separator + 1)..];
        int extension = fileName.LastIndexOf('.');
        return extension > 0 ? fileName[..extension] : fileName;
    }

    private static string Normalize(string value) =>
        new(value.Where(char.IsLetterOrDigit).Select(char.ToLowerInvariant).ToArray());

    private static long SafeSize(Func<string, long>? sizeProvider, string path)
    {
        try { return sizeProvider?.Invoke(path) ?? 0L; }
        catch { return 0L; }
    }
}
