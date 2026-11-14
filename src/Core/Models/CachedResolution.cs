#nullable enable
using System;

namespace RadialLauncher.Core.Models;

/// <summary>Persisted entry in the Steam resolution cache.</summary>
public class CachedResolution
{
    public string? AppId { get; set; }
    public string DisplayName { get; set; } = "";
    public double Confidence { get; set; }
    public string Method { get; set; } = "";
    public DateTime CachedAt { get; set; } = DateTime.UtcNow;
    public int ResolverVersion { get; set; }
}
