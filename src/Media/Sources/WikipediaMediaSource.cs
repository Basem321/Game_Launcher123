#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Media.Sources;

/// <summary>Media source resolving game synopsis and box cover from Wikipedia.</summary>
public class WikipediaMediaSource : IMediaSource
{
    public string Name => "Wikipedia";

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        var trace = query.Trace as MediaLookupTrace;
        return await WikipediaMediaService.SearchCandidatesAsync(query.Title, query.Candidates, ct, trace);
    }
}
