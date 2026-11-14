#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Models;
using RadialLauncher.Media;

namespace RadialLauncher;

/// <summary>Static facade delegating game media resolution to MediaResolver.</summary>
public static class GameMediaResolver
{
    public static event Action? NotAGameVerdictRecorded
    {
        add => MediaResolver.NotAGameVerdictRecorded += value;
        remove => MediaResolver.NotAGameVerdictRecorded -= value;
    }

    public static async Task<GameMediaInfo?> ResolveAsync(
        string gameTitle, CancellationToken ct, string? requestedSteamAppId = null, string? localIconPath = null,
        string? uniqueId = null)
    {
        var query = new MediaQuery
        {
            Title = gameTitle,
            SteamAppId = requestedSteamAppId,
            LocalIconPath = localIconPath,
            UniqueId = uniqueId
        };
        var result = await MediaResolver.Default.ResolveAsync(query, ct);
        if (result == null) return null;
        if (result is GameMediaInfo gmi) return gmi;
        return new GameMediaInfo
        {
            Title = result.Title,
            AppId = result.AppId,
            IgdbGameId = result.IgdbGameId,
            Source = result.Source,
            Genre = result.Genre,
            Description = result.Description,
            HeroUrl = result.HeroUrl,
            PosterUrl = result.PosterUrl,
            LogoUrl = result.LogoUrl,
            CoverUrl = result.CoverUrl,
            VideoUrl = result.VideoUrl,
            VideoType = result.VideoType,
            VideoIds = result.VideoIds,
            LocalHeroPath = result.LocalHeroPath,
            LocalLogoPath = result.LocalLogoPath,
            CachedAt = result.CachedAt,
            LookupVersion = result.LookupVersion,
            BackgroundCandidates = result.BackgroundCandidates,
            AlternativeSteamMatches = result.AlternativeSteamMatches,
            ImageSource = result.ImageSource,
            VideoSource = result.VideoSource,
            SteamGridDbGameId = result.SteamGridDbGameId,
            DominantColor = result.DominantColor,
            IsPanoramicBackground = result.IsPanoramicBackground,
            SteamLookupResult = result.SteamLookupResult,
            IgdbLookupResult = result.IgdbLookupResult,
            SteamGridDbLookupResult = result.SteamGridDbLookupResult
        };
    }
}
