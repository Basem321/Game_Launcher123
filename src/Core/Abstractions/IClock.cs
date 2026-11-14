#nullable enable
using System;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Abstracts system clock for deterministic testing of cache TTL and timings.</summary>
public interface IClock
{
    DateTime UtcNow { get; }
}
