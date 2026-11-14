#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Resolves a game title to a verified Steam AppID.</summary>
public interface ISteamIdResolver
{
    Task<ResolutionResult?> ResolveSteamIdAsync(string gameName, CancellationToken ct = default);
}
