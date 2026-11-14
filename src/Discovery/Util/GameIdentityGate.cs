#nullable enable
using System;

namespace RadialLauncher.Discovery.Util;

/// <summary>
/// Decides whether a discovered entry is a real game. Steam and IGDB are the two
/// authorities: a title neither of them knows is not a game and is removed from the
/// library. SteamGridDB / Media Proxy / Wikipedia / Local stay artwork-only sources
/// and can never prove (or disprove) a title.
/// </summary>
public static class GameIdentityGate
{
    /// <summary>Source key under which "not a game" verdicts are stored in MediaFailureCache.</summary>
    public const string GateSource = "GameGate";

    /// <summary>Steam's sandbox demo (AppID 480, "Spacewar") ships with the client and is never a library game.</summary>
    public static bool IsPlaceholderTitle(string? name, string? appId)
    {
        if (!string.IsNullOrWhiteSpace(appId) && appId.Trim() == "480") return true;
        string norm = NameNormalizer.Normalize(name ?? "");
        return norm == "spacewar";
    }

    /// <summary>
    /// True when both authoritative sources definitively answered "unknown" for a title
    /// that nobody pinned manually. Any other outcome (override, manual entry, network
    /// error, rate limit, invalid key) keeps the game — fail open, never delete on doubt.
    /// </summary>
    public static bool ShouldDropAsNotAGame(
        bool isManual, bool hasManualOverride, bool steamNotFound, bool igdbNotFound)
        => !isManual && !hasManualOverride && steamNotFound && igdbNotFound;
}
