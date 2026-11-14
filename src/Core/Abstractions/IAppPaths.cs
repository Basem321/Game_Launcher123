#nullable enable

namespace RadialLauncher.Core.Abstractions;

/// <summary>Standard file and directory paths used by the application.</summary>
public interface IAppPaths
{
    string AppDataDir { get; }
    string CacheDir { get; }
    string LogsDir { get; }
    string GroupsRoot { get; }
}
