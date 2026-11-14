#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Media.Sources;

/// <summary>Media source delegating to hosted proxy endpoint.</summary>
public class ProxyMediaSource : IMediaSource
{
    public string Name => "Proxy";

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        var trace = query.Trace as MediaLookupTrace;
        return await ProxyMediaService.SearchCandidatesAsync(query.Title, query.Candidates, ct, trace);
    }
}
