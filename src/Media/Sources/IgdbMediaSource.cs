#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Media.Sources;

/// <summary>Media source resolving cover, metadata, and trailers from IGDB.</summary>
public class IgdbMediaSource : IMediaSource
{
    private readonly IgdbMediaService _service;

    public IgdbMediaSource(IgdbMediaService service) =>
        _service = service ?? throw new System.ArgumentNullException(nameof(service));

    public string Name => "IGDB";

    public async Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct)
    {
        var trace = query.Trace as MediaLookupTrace;
        string igdbOverrideId = query.Override?.IgdbGameId ?? "";
        if (!string.IsNullOrWhiteSpace(igdbOverrideId))
        {
            return await _service.SearchByIdAsync(igdbOverrideId, query.Title, ct, trace);
        }
        return await _service.SearchCandidatesAsync(query.Title, query.Candidates, ct, trace);
    }
}
