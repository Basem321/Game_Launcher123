#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Infrastructure.Graphics;

/// <summary>Generates 1920x1080 procedural gradient background artwork from the installed game icon and title.</summary>
public class LocalFallbackSource : IMediaSource
{
    public string Name => "Local";

    public Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        string key = SteamMediaService.CleanGameTitle(query.Title);
        string localPath = BackgroundArtworkService.CreateLocalFallback(
            query.Title, query.LocalIconPath, key + "|" + (query.LocalIconPath ?? ""), out string dominantColor);

        var media = new MediaResult
        {
            Title = query.Title,
            Source = "Local",
            HeroUrl = new Uri(localPath).AbsoluteUri,
            PosterUrl = new Uri(localPath).AbsoluteUri,
            LocalHeroPath = localPath,
            ImageSource = "Local icon/title fallback",
            DominantColor = dominantColor,
            IsPanoramicBackground = false,
            CachedAt = DateTime.UtcNow,
            LookupVersion = SteamMediaService.CurrentLookupVersion
        };

        return Task.FromResult<MediaResult?>(media);
    }
}
