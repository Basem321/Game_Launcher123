#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;

namespace RadialLauncher.Discovery.Providers;

public partial class FolderScanProvider
{
    // ─── Scan Shortcuts in a folder (.lnk and .url) ───────────────────────────
    void ScanShortcutsInFolder(string folder, List<DetectedGame> games, HashSet<string> seen)
    {
        if (string.IsNullOrEmpty(folder) || !Directory.Exists(folder)) return;

        // .lnk shortcuts
        try
        {
            foreach (var lnk in Directory.GetFiles(folder, "*.lnk"))
            {
                try
                {
                    var name = Path.GetFileNameWithoutExtension(lnk);
                    if (string.IsNullOrEmpty(name) || IsExcludedShortcutName(name)) continue;

                    string cleanName = NameCleaner.Clean(name);
                    if (string.IsNullOrWhiteSpace(cleanName)) cleanName = name;

                    var uid = $"LNK_{NameNormalizer.Normalize(cleanName)}";
                    if (!seen.Add(uid)) continue;

                    string target = Config.ShortcutTarget(lnk);
                    string exePath = "";
                    string installDir = "";
                    if (!string.IsNullOrEmpty(target) && File.Exists(target))
                    {
                        if (target.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                        {
                            exePath = target;
                            installDir = Path.GetDirectoryName(target) ?? "";
                        }
                    }

                    games.Add(new DetectedGame(
                        Name: cleanName,
                        Source: "FolderScan",
                        LaunchTarget: lnk,
                        LaunchArgs: "",
                        InstallDir: installDir,
                        ExePath: exePath,
                        SteamAppId: "",
                        UniqueId: uid
                    ) { RawName = name });
                }
                catch { }
            }
        }
        catch { }

        // .url Internet Shortcuts (e.g. Steam shortcuts like "Fart Together Demo.url")
        try
        {
            foreach (var urlFile in Directory.GetFiles(folder, "*.url"))
            {
                try
                {
                    string name = Path.GetFileNameWithoutExtension(urlFile);
                    if (string.IsNullOrEmpty(name) || IsExcludedShortcutName(name)) continue;

                    string[] lines = File.ReadAllLines(urlFile);
                    string targetUrl = "";
                    string iconFile = "";
                    foreach (var line in lines)
                    {
                        var trimmed = line.Trim();
                        if (trimmed.StartsWith("URL=", StringComparison.OrdinalIgnoreCase))
                            targetUrl = trimmed.Substring(4).Trim();
                        else if (trimmed.StartsWith("IconFile=", StringComparison.OrdinalIgnoreCase))
                            iconFile = trimmed.Substring(9).Trim();
                    }

                    if (string.IsNullOrEmpty(targetUrl)) continue;

                    string cleanName = NameCleaner.Clean(name);
                    if (string.IsNullOrWhiteSpace(cleanName)) cleanName = name;

                    string appId = "";
                    if (targetUrl.StartsWith("steam://rungameid/", StringComparison.OrdinalIgnoreCase))
                    {
                        appId = targetUrl.Substring("steam://rungameid/".Length).Trim().TrimEnd('/');
                    }

                    string uid = !string.IsNullOrEmpty(appId)
                        ? $"Steam_{appId}"
                        : $"URL_{NameNormalizer.Normalize(cleanName)}";

                    if (!seen.Add(uid)) continue;

                    games.Add(new DetectedGame(
                        Name: cleanName,
                        Source: "FolderScan",
                        LaunchTarget: targetUrl,
                        LaunchArgs: "",
                        InstallDir: "", // .url internet shortcuts do not have an installation directory
                        ExePath: !string.IsNullOrEmpty(iconFile) && File.Exists(iconFile) ? iconFile : "",
                        SteamAppId: appId,
                        UniqueId: uid
                    ) { RawName = name });
                }
                catch { }
            }
        }
        catch { }
    }

}
