#nullable enable
using RadialLauncher.Core.Models;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Cache for resolved game media info.</summary>
public interface IMediaCache
{
    bool TryGet(string key, out MediaResult? result);
    void Set(string key, MediaResult result);
    void Save();
}
