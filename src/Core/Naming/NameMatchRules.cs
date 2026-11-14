#nullable enable
using System;
using System.Linq;

namespace RadialLauncher.Discovery.Util;

public static class NameMatchRules
{
    public static double Similarity(string candidate, string result) =>
        NameCleaner.LevenshteinSimilarity(candidate, result);

    public static bool IsAccepted(NameCandidate candidate, string resultTitle, string rawName, out double similarity)
    {
        similarity = Similarity(candidate.Name, resultTitle);
        double threshold = candidate.Reduced ? 0.95 : 0.80;
        if (similarity >= threshold) return true;

        string result = NameNormalizer.Normalize(NameCleaner.Clean(resultTitle));
        if (result.Length < 5) return false;
        string raw = NameNormalizer.Normalize(rawName);
        if (result.Length == 0 || raw.Length == 0) return false;

        return (" " + raw + " ").Contains(" " + result + " ", StringComparison.OrdinalIgnoreCase);
    }

    public static bool ContainsContiguousTitle(string resultTitle, string rawName)
    {
        string result = NameNormalizer.Normalize(NameCleaner.Clean(resultTitle));
        if (result.Length < 5) return false;
        string raw = NameNormalizer.Normalize(rawName);
        return result.Length > 0 && raw.Length > 0 &&
               (" " + raw + " ").Contains(" " + result + " ", StringComparison.OrdinalIgnoreCase);
    }
}
