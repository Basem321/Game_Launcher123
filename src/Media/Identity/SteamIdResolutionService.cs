#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Discovery;

/// <summary>Service resolving game identity to Steam AppIDs, implementing ISteamIdResolver.</summary>
public class SteamIdResolutionService : ISteamIdResolver
{
    public Task<ResolutionResult?> ResolveSteamIdAsync(string gameName, CancellationToken ct = default)
    {
        var game = new DetectedGame(gameName, "Manual", "", "", "", "", "", gameName);
        return ResolveAsync(game, ct);
    }

    public async Task<ResolutionResult?> ResolveAsync(DetectedGame game, CancellationToken ct = default)
    {
        return await SteamIdResolver.ResolveAsync(game, ct);
    }
}
