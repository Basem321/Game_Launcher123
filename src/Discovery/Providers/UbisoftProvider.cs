using Microsoft.Win32;
using RadialLauncher.Discovery.Util;

namespace RadialLauncher.Discovery.Providers;

public class UbisoftProvider : IGameProvider
{
    public string Name => "Ubisoft";

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            // Ubisoft Connect stores installs in registry
            using var instKey = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs");
            if (instKey != null)
            {
                foreach (var subName in instKey.GetSubKeyNames())
                {
                    ct.ThrowIfCancellationRequested();
                    try
                    {
                        using var sub = instKey.OpenSubKey(subName);
                        if (sub == null) continue;
                        var installDir = sub.GetValue("InstallDir") as string;
                        if (string.IsNullOrEmpty(installDir) || !Directory.Exists(installDir)) continue;
                        var name = Path.GetFileName(installDir.TrimEnd('\\', '/'));
                        if (string.IsNullOrEmpty(name)) continue;
                        games.Add(new DetectedGame(
                            Name: NameNormalizer.CleanDisplay(name), Source: "Ubisoft",
                            LaunchTarget: $"uplay://launch/{subName}/0",
                            LaunchArgs: "", InstallDir: installDir, ExePath: "",
                            SteamAppId: "", UniqueId: $"Ubisoft_{subName}"));
                    }
                    catch { }
                }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }
}

