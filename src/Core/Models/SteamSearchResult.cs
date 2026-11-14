namespace RadialLauncher.Core.Models;

/// <summary>Search hit returned by Steam Store API.</summary>
public record SteamSearchResult(
    string AppId,
    string Name,
    string CapsuleUrl
);
