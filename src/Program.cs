using System;
using System.IO;
using System.Threading;
using System.Windows;

namespace RadialLauncher
{
    static class Program
    {
        [STAThread]
        static int Main(string[] args)
        {
            try
            {
                string target;
                bool demo, install, uninstall, rescan, generate;
                ParseArgs(args, out target, out demo, out install, out uninstall, out rescan, out generate);

                if (install)
                {
                    ShellIntegration.Install(ExePath());
                    return 0;
                }
                if (uninstall)
                {
                    ShellIntegration.Uninstall();
                    return 0;
                }
                if (args.Length > 0 && (HasFlag(args, "-h") || HasFlag(args, "--help") || HasFlag(args, "/?")))
                {
                    Config.MessageBox(Usage(), false);
                    return 0;
                }
                if (args.Length > 0 && (HasFlag(args, "--version") || HasFlag(args, "-v")))
                {
                    Config.MessageBox("Radial Launcher v4.0\nCreated by ashen.exe\nhttps://github.com/ashen-exe/radial-launcher", false);
                    return 0;
                }

                if (generate)
                {
                    Discovery.GameDiscoveryService.Initialize(forceRescan: true);
                    Discovery.GameDiscoveryService.RescanAsync(CancellationToken.None).GetAwaiter().GetResult();
                    return 0;
                }

                if (HasFlag(args, "--media-report"))
                {
                    MediaReportService.RunForLocalLibraryAsync(CancellationToken.None).GetAwaiter().GetResult();
                    return 0;
                }

                // Initialize Game Discovery Service (scans all 10 providers in parallel)
                Discovery.GameDiscoveryService.Initialize(rescan);

                GroupConfig group;
                if (demo || target == null)
                {
                    group = Config.LoadGamesHub();
                }
                else
                {
                    group = Config.Load(target);
                    if (group == null || group.Items == null || group.Items.Count == 0)
                        group = Config.LoadGamesHub();
                }

                // BUG-01 Fix:
                // If it's a first run or a forced rescan, the cache may not have been created yet,
                // so group.Items.Count is 0 until RadialWindow displays the loading overlay and discovers games.
                // Only exit early with an error message if this is NOT a first run, NOT a rescan,
                // AND there really are no items to launch.
                if (group.Items.Count == 0 && !Discovery.GameDiscoveryService.IsFirstRun && !rescan)
                {
                    Config.MessageBox("No launchable items found.", true);
                    return 1;
                }

                Application app = new Application();
                app.ShutdownMode = ShutdownMode.OnMainWindowClose;
                RadialWindow window = new RadialWindow(group);
                app.Run(window);
                return 0;
            }
            catch (Exception ex)
            {
                Config.MessageBox(ex.Message + "\n\n" + ex.GetType().Name + ex.StackTrace, true);
                return 1;
            }
        }

        static string ExePath()
        {
            try
            {
                return Environment.ProcessPath ?? AppContext.BaseDirectory;
            }
            catch { return "RadialLauncher.exe"; }
        }

        static void ParseArgs(string[] args, out string target, out bool demo,
            out bool install, out bool uninstall, out bool rescan, out bool generate)
        {
            target = null;
            demo = false;
            install = false;
            uninstall = false;
            rescan = false;
            generate = false;
            for (int i = 0; i < args.Length; i++)
            {
                string a = args[i];
                if (a.Equals("--open", StringComparison.OrdinalIgnoreCase))
                {
                    if (i + 1 < args.Length) target = args[++i];
                }
                else if (a.Equals("--demo", StringComparison.OrdinalIgnoreCase)) demo = true;
                else if (a.Equals("--rescan", StringComparison.OrdinalIgnoreCase)) rescan = true;
                else if (a.Equals("--generate", StringComparison.OrdinalIgnoreCase)) generate = true;
                else if (a.Equals("--install", StringComparison.OrdinalIgnoreCase)) install = true;
                else if (a.Equals("--uninstall", StringComparison.OrdinalIgnoreCase)) uninstall = true;
                else if (a.StartsWith("--", StringComparison.Ordinal) || a.StartsWith("/", StringComparison.Ordinal))
                {
                    // unknown flag: ignore
                }
                else target = a;
            }
        }

        static bool HasFlag(string[] args, string flag)
        {
            foreach (string a in args)
                if (a.Equals(flag, StringComparison.OrdinalIgnoreCase)) return true;
            return false;
        }

        static string Usage()
        {
            return "Radial Launcher — a Fortnite-style radial game launcher.\n\n" +
                "Usage:\n" +
                "  RadialLauncher.exe                  open the game launcher\n" +
                "  RadialLauncher.exe <folder>         wheel for that folder's contents\n" +
                "  RadialLauncher.exe <group.json>     wheel from a config file\n" +
                "  RadialLauncher.exe --rescan         rescan all 10 game providers\n" +
                "  RadialLauncher.exe --generate       run full game discovery scan and exit\n" +
                "  RadialLauncher.exe --media-report  resolve artwork and report non-Steam library titles\n" +
                "  RadialLauncher.exe --install        add \"Open Radial Menu\" to folder right-click\n" +
                "  RadialLauncher.exe --uninstall      remove the right-click entry\n\n" +
                "Controls: click a slice to launch · mouse wheel = pages · 1-9 = direct launch\n" +
                "Esc = back/close · C = chronological order · W = gaming wrapped.";
        }
    }
}
