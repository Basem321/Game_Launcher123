#nullable enable
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using RadialLauncher.Core.Models;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.Infrastructure.Windows;

/// <summary>
/// Monitors running game processes in the background to track playtime and launch history without admin rights.
/// </summary>
public static class GameProcessMonitor
{
    private static int _activeMonitors;

    public static bool IsMonitoring => Volatile.Read(ref _activeMonitors) > 0;

    /// <summary>
    /// Starts background tracking for an item if a valid game executable is known.
    /// Quietly skips URI-only games without an executable.
    /// </summary>
    public static void TrackGame(ItemConfig item)
    {
        if (item == null) return;
        string uniqueId = item.UniqueId ?? item.Label ?? "";
        if (string.IsNullOrWhiteSpace(uniqueId)) return;

        // Record the launch timestamp and increment launch count immediately
        LaunchHistoryStore.Instance.RecordLaunch(uniqueId);

        string? exePath = ResolveExePath(item);
        if (string.IsNullOrEmpty(exePath) || !File.Exists(exePath))
        {
            // URI-only game or no local executable known; skip quietly
            return;
        }

        if (ProcessLauncher.IsHelperExecutable(exePath))
        {
            return;
        }

        string winDir = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
        if (!string.IsNullOrEmpty(winDir) && exePath.StartsWith(winDir, StringComparison.OrdinalIgnoreCase))
        {
            return;
        }

        string processName = Path.GetFileNameWithoutExtension(exePath);
        if (string.IsNullOrWhiteSpace(processName)) return;

        Interlocked.Increment(ref _activeMonitors);

        Task.Run(async () =>
        {
            try
            {
                MediaLookupDiagnostics.WriteLog("(playtime)", "StartMonitor", $"Monitoring {processName}");

                // Wait up to 60 seconds (checking every 2 seconds) for the process to appear
                bool found = false;
                for (int i = 0; i < 30; i++)
                {
                    await Task.Delay(2000);
                    try
                    {
                        var procs = Process.GetProcessesByName(processName);
                        if (procs.Length > 0)
                        {
                            found = true;
                            break;
                        }
                    }
                    catch { }
                }

                if (!found)
                {
                    MediaLookupDiagnostics.WriteLog("(playtime)", "Timeout", $"{processName} did not start within 60s");
                    return;
                }

                // Process is running; poll every 30 seconds and accumulate playtime
                var sw = Stopwatch.StartNew();
                while (true)
                {
                    await Task.Delay(30000);

                    bool isAlive = false;
                    try
                    {
                        var procs = Process.GetProcessesByName(processName);
                        isAlive = procs.Length > 0;
                    }
                    catch { }

                    double elapsedMinutes = sw.Elapsed.TotalMinutes;
                    if (elapsedMinutes >= 0.5)
                    {
                        LaunchHistoryStore.Instance.AddMinutes(uniqueId, elapsedMinutes);
                        sw.Restart();
                    }

                    if (!isAlive)
                    {
                        break;
                    }
                }

                // Save any remaining fraction of time
                double remaining = sw.Elapsed.TotalMinutes;
                if (remaining >= 0.1)
                {
                    LaunchHistoryStore.Instance.AddMinutes(uniqueId, remaining);
                }

                MediaLookupDiagnostics.WriteLog("(playtime)", "Exited", $"{processName} session ended");
            }
            catch (Exception ex)
            {
                MediaLookupDiagnostics.WriteLog("(playtime)", "Error", ex.Message);
            }
            finally
            {
                if (AppSettings.Current.GameGuardEnabled)
                {
                    GuardPipeClient.NotifyGameStopped((uint)Environment.ProcessId);
                }
                Interlocked.Decrement(ref _activeMonitors);
                CheckShutdown();
            }
        });
    }

    private static string? ResolveExePath(ItemConfig item)
    {
        if (!string.IsNullOrEmpty(item.ExePath) && File.Exists(item.ExePath))
            return item.ExePath;

        if (!string.IsNullOrEmpty(item.Path) && item.Path.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && File.Exists(item.Path))
            return item.Path;

        if (!string.IsNullOrEmpty(item.IconPath) && item.IconPath.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) && File.Exists(item.IconPath))
            return item.IconPath;

        return null;
    }

    private static void CheckShutdown()
    {
        if (Volatile.Read(ref _activeMonitors) == 0)
        {
            try
            {
                Application? app = Application.Current;
                if (app != null)
                {
                    app.Dispatcher.Invoke(() =>
                    {
                        if (app.Windows.Count == 0)
                        {
                            app.Shutdown();
                        }
                    });
                }
            }
            catch { }
        }
    }
}
