#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Media.Sources;

/// <summary>Media source resolving artwork, banners, and transparent logos from SteamGridDB.</summary>
public class SteamGridDbSource : IMediaSource
{
    public string Name => "SteamGridDB";

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        var trace = query.Trace as MediaLookupTrace ?? MediaLookupDiagnostics.Begin(query.Title, query.Candidates);
        string sgdbOverrideId = query.Override?.SteamGridDbGameId ?? "";
        if (!string.IsNullOrWhiteSpace(sgdbOverrideId))
        {
            return await SteamGridDbService.SearchByIdAsync(sgdbOverrideId, query.Title, ct, trace);
        }
        return await SteamGridDbService.SearchAsync(query.Title, query.Candidates, ct, trace);
    }
}
