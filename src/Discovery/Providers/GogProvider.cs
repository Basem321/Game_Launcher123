using Microsoft.Win32;

namespace RadialLauncher.Discovery.Providers;

public class GogProvider : IGameProvider
{
    public string Name => "GOG";

    public Task<IReadOnlyList<DetectedGame>> DiscoverAsync(CancellationToken ct)
    {
        var games = new List<DetectedGame>();
        try
        {
            using var gamesKey = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\WOW6432Node\GOG.com\Games");
            if (gamesKey != null)
            {
                foreach (var subName in gamesKey.GetSubKeyNames())
                {
                    ct.ThrowIfCancellationRequested();
                    try
                    {
                        using var sub = gamesKey.OpenSubKey(subName);
                        if (sub == null) continue;
                        var name = sub.GetValue("GAMENAME") as string ?? sub.GetValue("gameName") as string;
                        var gameId = sub.GetValue("gameID") as string ?? subName;
                        var exe = sub.GetValue("EXE") as string ?? sub.GetValue("exe") as string;
                        var path = sub.GetValue("PATH") as string ?? sub.GetValue("path") as string;
                        if (string.IsNullOrEmpty(name)) continue;
                        string exePath = "";
                        if (!string.IsNullOrEmpty(path) && !string.IsNullOrEmpty(exe))
                            exePath = Path.Combine(path, exe);
                        else if (!string.IsNullOrEmpty(exe))
                            exePath = exe;
                        games.Add(new DetectedGame(
                            Name: name, Source: "GOG",
                            LaunchTarget: !string.IsNullOrEmpty(exePath) ? exePath : $"goggalaxy://openGameView/{gameId}",
                            LaunchArgs: "", InstallDir: path ?? "", ExePath: exePath,
                            SteamAppId: "", UniqueId: $"GOG_{gameId}"));
                    }
                    catch { }
                }
            }
        }
        catch { }
        return Task.FromResult<IReadOnlyList<DetectedGame>>(games);
    }
}
