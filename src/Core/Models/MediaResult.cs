#nullable enable
using System;
using System.Collections.Generic;

namespace RadialLauncher.Core.Models;

/// <summary>Candidate image URL and resolution metadata.</summary>
public class GameMediaImageCandidate
{
    public string Url { get; set; } = "";
    public string Source { get; set; } = "";
    public bool IsPanoramicFallback { get; set; }
    public int Width { get; set; }
    public int Height { get; set; }
    public double Score { get; set; }
}

/// <summary>Alternative matching title and similarity score from Steam search.</summary>
public class SteamMediaAlternative
{
    public string AppId { get; set; } = "";
    public string Name { get; set; } = "";
    public double Similarity { get; set; }
}

/// <summary>Resolved artwork, video, logo, and metadata for a game title.</summary>
public class MediaResult
{
    public string Title { get; set; } = "";
    public string AppId { get; set; } = "";
    public string IgdbGameId { get; set; } = "";
    public string Source { get; set; } = "";
    public string Genre { get; set; } = "";
    public string Description { get; set; } = "";
    public string HeroUrl { get; set; } = "";
    public string PosterUrl { get; set; } = "";
    public string LogoUrl { get; set; } = "";
    public string CoverUrl { get; set; } = "";
    public string VideoUrl { get; set; } = "";
    public string VideoType { get; set; } = "";
    public List<string> VideoIds { get; set; } = new();
    public string LocalHeroPath { get; set; } = "";
    public string LocalLogoPath { get; set; } = "";
    public DateTime CachedAt { get; set; }
    public int LookupVersion { get; set; }
    public List<GameMediaImageCandidate> BackgroundCandidates { get; set; } = new();
    public List<SteamMediaAlternative> AlternativeSteamMatches { get; set; } = new();
    public string ImageSource { get; set; } = "";
    public string VideoSource { get; set; } = "";
    public string SteamGridDbGameId { get; set; } = "";
    public string DominantColor { get; set; } = "#191624";
    public bool IsPanoramicBackground { get; set; }
    public string SteamLookupResult { get; set; } = "";
    public string IgdbLookupResult { get; set; } = "";
    public string SteamGridDbLookupResult { get; set; } = "";
}

/// <summary>Backward-compatible alias for MediaResult.</summary>
public class GameMediaInfo : MediaResult
{
}
