#nullable enable
using System.Threading;
using System.Threading.Tasks;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Represents a source capable of resolving game media (artwork, logos, videos, metadata).</summary>
public interface IMediaSource
{
    /// <summary>Unique name of the media source (e.g. "Steam", "IGDB", "Local").</summary>
    string Name { get; }

    /// <summary>Resolves media for the given game query.</summary>
    Task<MediaResult?> ResolveAsync(MediaQuery query, CancellationToken ct);
}
