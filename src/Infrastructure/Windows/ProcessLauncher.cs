#nullable enable
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using RadialLauncher.Core.Naming;
using RadialLauncher.Core.Models;

namespace RadialLauncher.Infrastructure.Windows;

/// <summary>Starts processes, games, and URL protocol handlers from ItemConfig items.</summary>
public static class ProcessLauncher
{
    public static bool IsHelperExecutable(string? exePath)
    {
        return ExecutableClassifier.IsHelperExecutable(exePath);
    }

    public static string? FindExecutableInFolder(string? dir)
    {
        if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;
        try
        {
            var exes = new System.Collections.Generic.List<string>(
                Directory.GetFiles(dir, "*.exe", SearchOption.TopDirectoryOnly));
            foreach (var sub in Directory.GetDirectories(dir))
            {
                try { exes.AddRange(Directory.GetFiles(sub, "*.exe", SearchOption.TopDirectoryOnly)); }
                catch { }
            }
            return ExecutableClassifier.SelectPrimaryExecutable(
                exes,
                Path.GetFileName(Path.TrimEndingDirectorySeparator(dir)),
                path => new FileInfo(path).Length);
        }
        catch { }
        return null;
    }

    public static void Launch(ItemConfig item)
    {
        try
        {
            string targetPath = item.Path ?? "";

            // If targetPath is a directory, resolve the actual game executable inside it instead of opening Explorer
            if (!string.IsNullOrEmpty(targetPath) && Directory.Exists(targetPath))
            {
                string? realExe = FindExecutableInFolder(targetPath);
                if (!string.IsNullOrEmpty(realExe))
                {
                    targetPath = realExe;
                }
            }

            if (string.IsNullOrEmpty(targetPath) ||
                (!File.Exists(targetPath) &&
                 !targetPath.StartsWith("steam:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("com.epicgames.launcher:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("uplay:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("battlenet:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("origin:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("goggalaxy:", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase) &&
                 !targetPath.StartsWith("http", StringComparison.OrdinalIgnoreCase)))
            {
                if (!string.IsNullOrEmpty(item.SteamAppId))
                {
                    targetPath = "steam://rungameid/" + item.SteamAppId;
                }
                else if (!string.IsNullOrEmpty(item.Label))
                {
                    string clean = SteamMediaService.CleanGameTitle(item.Label);
                    if (SteamMediaService.AppIdCache.TryGetValue(clean, out var appId) && !string.IsNullOrEmpty(appId))
                    {
                        targetPath = "steam://rungameid/" + appId;
                    }
                }
            }

            if (string.IsNullOrEmpty(targetPath) || (!File.Exists(targetPath) && !targetPath.Contains("://") && !targetPath.StartsWith("shell:AppsFolder", StringComparison.OrdinalIgnoreCase)))
            {
                Config.MessageBox("Could not start \"" + (item.Label ?? "item") + "\": valid launch executable or URI not found.", true);
                return;
            }

            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = targetPath;
            psi.Arguments = item.Args ?? "";
            if (!string.IsNullOrEmpty(item.WorkingDir) && Directory.Exists(item.WorkingDir))
                psi.WorkingDirectory = item.WorkingDir;
            else if (File.Exists(targetPath))
                psi.WorkingDirectory = Path.GetDirectoryName(targetPath);
            psi.UseShellExecute = true;
            Process.Start(psi);
        }
        catch (Exception ex)
        {
            Config.MessageBox("Could not start \"" + (item.Label ?? "item") + "\": " + ex.Message, true);
        }
    }
}
