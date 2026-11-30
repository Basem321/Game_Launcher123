#nullable enable
using System;
using System.IO;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>Provides standard directory and file paths used by Radial Launcher.</summary>
public class AppPaths : IAppPaths
{
    private static AppPaths? _default;
    public static AppPaths Default => _default ??= new AppPaths();

    public AppPaths(string? appDataDir = null, string? groupsRoot = null)
    {
        AppDataDir = appDataDir ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "RadialLauncher");
        GroupsRoot = groupsRoot ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Game Groups");
    }

    public string AppDataDir { get; }

    public string CacheDir => Path.Combine(AppDataDir, "Cache");

    public string LogsDir => Path.Combine(AppDataDir, "logs");

    public string GroupsRoot { get; }
}
