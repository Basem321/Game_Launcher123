#nullable enable
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Tracks provider failure history to avoid hammering unreachable or unhelpful endpoints.</summary>
public interface IFailureCache
{
    bool IsBlocked(string key, string source, out string reason);
    void Record(string key, string source, MediaFailureKind kind, string? details = null);
}
