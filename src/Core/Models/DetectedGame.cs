using System.IO;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Core.Models;

public record DetectedGame(
    string Name,
    string Source,          // Steam / Epic / GOG / Xbox / EA / Ubisoft / Battle.net / Registry / FolderScan / Manual
    string LaunchTarget,    // exe path or URI like steam://rungameid/123
    string LaunchArgs,
    string InstallDir,
    string ExePath,         // for icon extraction
    string SteamAppId,      // helps fetch images from Steam
    string UniqueId         // stable key for dedup
)
{
    public string RawName { get; init; }

    public string GetMediaLookupName()
    {
        if (!string.IsNullOrWhiteSpace(RawName)) return RawName;

        if (string.Equals(Source, "FolderScan", System.StringComparison.OrdinalIgnoreCase))
        {
            if (!string.IsNullOrWhiteSpace(InstallDir))
            {
                string folderName = Path.GetFileName(InstallDir.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
                if (MatchesDisplayName(folderName)) return folderName;
            }

            if (!string.IsNullOrWhiteSpace(LaunchTarget) &&
                LaunchTarget.EndsWith(".lnk", System.StringComparison.OrdinalIgnoreCase))
            {
                string shortcutName = Path.GetFileNameWithoutExtension(LaunchTarget);
                if (MatchesDisplayName(shortcutName)) return shortcutName;
            }
        }

        return Name;
    }

    private bool MatchesDisplayName(string candidate)
    {
        if (string.IsNullOrWhiteSpace(candidate)) return false;
        string cleaned = NameCleaner.Clean(candidate);
        return string.Equals(NameNormalizer.Normalize(cleaned), NameNormalizer.Normalize(Name),
            System.StringComparison.OrdinalIgnoreCase);
    }
}
