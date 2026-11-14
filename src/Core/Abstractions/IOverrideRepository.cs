#nullable enable
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Stores and retrieves user manual match overrides.</summary>
public interface IOverrideRepository
{
    OverrideEntry? TryGetOverride(string uniqueId);
    void SetOverride(string uniqueId, OverrideEntry entry);
    void RemoveOverride(string uniqueId);
}
