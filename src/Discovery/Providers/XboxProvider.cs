using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.Xml.Linq;

namespace RadialLauncher.Discovery.Providers;

public class XboxProvider : IGameProvider
{
    public string Name => "Xbox";

    static readonly HashSet<string> Excluded = new(StringComparer.OrdinalIgnoreCase)
    {
        "GamingServices", "XboxGameOverlay", "XboxIdentityProvider",
        "XboxSpeechToTextOverlay", "XboxGamingOverlay", "GameSave",
        "Microsoft.GamingApp", "Game Bar", "XboxApp"
    };

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            foreach (var xboxDir in DriveHelper.FindFolderOnAllDrives("XboxGames"))
            {
                ct.ThrowIfCancellationRequested();
                if (!Directory.Exists(xboxDir)) continue;

                try
                {
                    foreach (var gameDir in Directory.GetDirectories(xboxDir))
                    {
                        ct.ThrowIfCancellationRequested();
                        var name = Path.GetFileName(gameDir);
                        if (string.IsNullOrEmpty(name) || Excluded.Contains(name)) continue;

                        string launchTarget = null;
                        string exePath = null;
                        string displayName = name;
                        string packageFamilyName = null;
                        string identityName = null;
                        string packageVersion = null;

                        // Check for MicrosoftGame.config in root or Content
                        string configPath = Path.Combine(gameDir, "MicrosoftGame.config");
                        if (!File.Exists(configPath))
                            configPath = Path.Combine(gameDir, "Content", "MicrosoftGame.config");

                        if (File.Exists(configPath))
                        {
                            try
                            {
                                var doc = XDocument.Load(configPath);
                                var exeElem = doc.Descendants().FirstOrDefault(d => d.Name.LocalName == "Executable");
                                string exeName = exeElem?.Attribute("Name")?.Value?.Trim();
                                var titleElem = doc.Descendants().FirstOrDefault(d => d.Name.LocalName == "ShellTitle" || d.Name.LocalName == "Title");
                                if (!string.IsNullOrEmpty(titleElem?.Value))
                                    displayName = titleElem.Value.Trim();

                                if (!string.IsNullOrEmpty(exeName))
                                {
                                    string dir = Path.GetDirectoryName(configPath);
                                    string fullExe = Path.Combine(dir, exeName);
                                    if (File.Exists(fullExe))
                                    {
                                        exePath = fullExe;
                                        launchTarget = fullExe;
                                    }
                                }

                                var idElem = doc.Descendants().FirstOrDefault(d => d.Name.LocalName == "Identity");
                                identityName = idElem?.Attribute("Name")?.Value?.Trim();
                                packageVersion = idElem?.Attribute("Version")?.Value?.Trim();
                                packageFamilyName = doc.Descendants()
                                    .FirstOrDefault(d => d.Name.LocalName == "MainPackageFamilyName")?.Value?.Trim();
                                string appId = exeElem?.Attribute("Id")?.Value?.Trim() ?? "App";

                                if (!string.IsNullOrEmpty(packageFamilyName))
                                {
                                    launchTarget = $"shell:AppsFolder\\{packageFamilyName}!{appId}";
                                }
                            }
                            catch (Exception ex)
                            {
                                Trace.TraceWarning($"Xbox game metadata could not be read ({ex.GetType().Name}).");
                            }
                        }

                        // Fallback: look for game executables inside gameDir or Content
                        if (string.IsNullOrEmpty(exePath))
                        {
                            exePath = FindGameExecutable(gameDir);
                            if (string.IsNullOrEmpty(launchTarget))
                                launchTarget = exePath;
                        }

                        // If no executable and no verified shell target, do not create an invalid entry
                        if (string.IsNullOrEmpty(launchTarget) || Directory.Exists(launchTarget))
                            continue;

                        games.Add(new DetectedGame(
                            Name: NameNormalizer.CleanDisplay(displayName),
                            Source: "Xbox",
                            LaunchTarget: launchTarget,
                            LaunchArgs: "",
                            InstallDir: gameDir,
                            ExePath: exePath ?? "",
                            SteamAppId: "",
                            UniqueId: BuildUniqueId(name, packageFamilyName, identityName, packageVersion)));
                    }
                }
                catch { }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }

    private static string BuildUniqueId(string folderName, string packageFamilyName, string identityName, string version)
    {
        string stablePackageId = NameNormalizer.Normalize(packageFamilyName ?? string.Empty);
        if (!string.IsNullOrEmpty(stablePackageId))
            return $"Xbox_PFN_{stablePackageId}";

        string stableIdentity = NameNormalizer.Normalize(identityName ?? string.Empty);
        string stableVersion = NameNormalizer.Normalize(version ?? string.Empty);
        if (!string.IsNullOrEmpty(stableIdentity) && !string.IsNullOrEmpty(stableVersion))
            return $"Xbox_{stableIdentity}_v{stableVersion}";

        return $"Xbox_{NameNormalizer.Normalize(folderName)}";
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
                string dirName = Path.GetFileName(dir).ToLowerInvariant();
                var match = exes.FirstOrDefault(e => Path.GetFileNameWithoutExtension(e).ToLowerInvariant().Contains(dirName));
                return match ?? exes[0];
            }

            // Check Content subfolder
            string contentDir = Path.Combine(dir, "Content");
            if (Directory.Exists(contentDir))
            {
                var contentExes = Directory.GetFiles(contentDir, "*.exe", SearchOption.TopDirectoryOnly)
                    .Where(e => !Config.IsHelperExecutable(e))
                    .ToList();
                if (contentExes.Count > 0) return contentExes[0];
            }
        }
        catch { }
        return null;
    }
}
