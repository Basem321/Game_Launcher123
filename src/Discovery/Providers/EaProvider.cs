using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Xml.Linq;
using Microsoft.Win32;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery.Providers;

public class EAProvider : IGameProvider
{
    public string Name => "EA";

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            // EA App stores install info in registry
            string[] regPaths =
            {
                @"SOFTWARE\WOW6432Node\Electronic Arts\EA Desktop\InstallSuccessful",
                @"SOFTWARE\Electronic Arts\EA Desktop\InstallSuccessful",
                @"SOFTWARE\WOW6432Node\EA Games",
            };
            foreach (var rp in regPaths)
            {
                try
                {
                    using var key = Registry.LocalMachine.OpenSubKey(rp);
                    if (key == null) continue;
                    foreach (var subName in key.GetSubKeyNames())
                    {
                        ct.ThrowIfCancellationRequested();
                        try
                        {
                            using var sub = key.OpenSubKey(subName);
                            if (sub == null) continue;
                            var installDir = sub.GetValue("Install Dir") as string
                                          ?? sub.GetValue("Install Directory") as string;
                            if (string.IsNullOrEmpty(installDir) || !Directory.Exists(installDir)) continue;
                            var name = Path.GetFileName(installDir.TrimEnd('\\', '/'));
                            if (string.IsNullOrEmpty(name)) continue;

                            string exePath = FindGameExecutable(installDir);

                            games.Add(new DetectedGame(
                                Name: NameNormalizer.CleanDisplay(name), Source: "EA",
                                LaunchTarget: $"origin://launchgame/{subName}",
                                LaunchArgs: "", InstallDir: installDir, ExePath: exePath ?? "",
                                SteamAppId: "", UniqueId: $"EA_{subName}"));
                        }
                        catch { }
                    }
                }
                catch { }
            }

            // Also scan EA install locations across drives
            var eaDirs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            eaDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Origin Games"));
            eaDirs.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "EA Games"));
            foreach (var d in DriveHelper.FindFolderOnAllDrives("Origin Games")) eaDirs.Add(d);
            foreach (var d in DriveHelper.FindFolderOnAllDrives("EA Games")) eaDirs.Add(d);

            var seen = new HashSet<string>(games.Select(g => g.InstallDir), StringComparer.OrdinalIgnoreCase);
            foreach (var dir in eaDirs)
            {
                if (!Directory.Exists(dir)) continue;
                try
                {
                    foreach (var sub in Directory.GetDirectories(dir))
                    {
                        ct.ThrowIfCancellationRequested();
                        if (seen.Contains(sub)) continue;
                        var name = Path.GetFileName(sub);
                        if (string.IsNullOrEmpty(name)) continue;

                        string launchTarget = null;
                        string exePath = null;

                        // Check for __Installer\installerdata.xml
                        string installerXml = Path.Combine(sub, "__Installer", "installerdata.xml");
                        if (File.Exists(installerXml))
                        {
                            try
                            {
                                var doc = XDocument.Load(installerXml);
                                var contentId = doc.Descendants("contentID").FirstOrDefault()?.Value?.Trim();
                                var relExe = doc.Descendants("filePath").FirstOrDefault()?.Value?.Trim();
                                if (!string.IsNullOrEmpty(relExe))
                                {
                                    string fullExe = Path.Combine(sub, relExe.Replace('/', '\\'));
                                    if (File.Exists(fullExe))
                                    {
                                        exePath = fullExe;
                                    }
                                }
                                if (!string.IsNullOrEmpty(contentId))
                                {
                                    launchTarget = $"origin://launchgame/{contentId}";
                                }
                            }
                            catch { }
                        }

                        if (string.IsNullOrEmpty(exePath))
                        {
                            exePath = FindGameExecutable(sub);
                        }

                        if (string.IsNullOrEmpty(launchTarget))
                        {
                            launchTarget = exePath;
                        }

                        // Never accept a directory as a launch target
                        if (string.IsNullOrEmpty(launchTarget) || Directory.Exists(launchTarget)) continue;

                        games.Add(new DetectedGame(
                            Name: NameNormalizer.CleanDisplay(name), Source: "EA",
                            LaunchTarget: launchTarget, LaunchArgs: "",
                            InstallDir: sub, ExePath: exePath ?? "", SteamAppId: "",
                            UniqueId: $"EA_{NameNormalizer.Normalize(name)}"));
                        seen.Add(sub);
                    }
                }
                catch { }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }

    private static string FindGameExecutable(string dir)
    {
        if (string.IsNullOrEmpty(dir) || !Directory.Exists(dir)) return null;
        try
        {
            var exes = Directory.GetFiles(dir, "*.exe", SearchOption.TopDirectoryOnly)
                .Where(e => !Config.IsHelperExecutable(e))
                .ToList();

            if (exes.Count > 0)
            {
                // Prefer exe with similar name to directory
                string dirName = Path.GetFileName(dir).ToLowerInvariant();
                var match = exes.FirstOrDefault(e => Path.GetFileNameWithoutExtension(e).ToLowerInvariant().Contains(dirName));
                return match ?? exes[0];
            }

            // Check 1 subfolder deep (e.g. Game, bin)
            foreach (var sub in Directory.GetDirectories(dir))
            {
                var subExes = Directory.GetFiles(sub, "*.exe", SearchOption.TopDirectoryOnly)
                    .Where(e => !Config.IsHelperExecutable(e))
                    .ToList();
                if (subExes.Count > 0) return subExes[0];
            }
        }
        catch { }
        return null;
    }
}
