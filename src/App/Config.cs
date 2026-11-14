#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Windows.Media;
using RadialLauncher.App.Theming;
using RadialLauncher.Core.Models;
using RadialLauncher.Core.Wheel;
using RadialLauncher.Infrastructure.Storage;
using RadialLauncher.Infrastructure.Windows;

namespace RadialLauncher;

/// <summary>
/// Static facade for wheel configuration, settings, theming, and launching.
/// Delegates specialized concerns to WheelConfigLoader, ProcessLauncher,
/// PlaytimeTracker, ColorHelper, and WheelPaginator.
/// </summary>
public static class Config
{
    public class UITheme : RadialLauncher.App.Theming.UITheme
    {
    }

    public static string GroupsRoot => WheelConfigLoader.GroupsRoot;

    public static GroupConfig Load(string target) =>
        WheelConfigLoader.Load(target);

    public static GroupConfig FromJsonFile(string jsonPath) =>
        WheelConfigLoader.FromJsonFile(jsonPath);

    public static GroupConfig SingleFile(string file) =>
        WheelConfigLoader.SingleFile(file);

    public static GroupConfig LoadGamesHub() =>
        WheelConfigLoader.LoadGamesHub();

    public static GroupConfig? LoadSubWheel(string name, GroupConfig from) =>
        WheelConfigLoader.LoadSubWheel(name, from);

    public static GroupConfig? LoadHubWheel() =>
        WheelConfigLoader.LoadHubWheel();

    public static HashSet<string> ExcludedNonGameApps => WheelConfigLoader.ExcludedNonGameApps;

    public static bool IsExcludedGame(string? label, string? path) =>
        WheelConfigLoader.IsExcludedGame(label, path);

    public static List<ItemConfig> AllGames() =>
        WheelConfigLoader.AllGames();

    public static Dictionary<string, double> Playtime =>
        PlaytimeTracker.GetPlaytime(GroupsRoot);

    public static double MinutesFor(string label) =>
        PlaytimeTracker.MinutesFor(label, GroupsRoot);

    public static string NormalizeKey(string s) =>
        PlaytimeTracker.NormalizeKey(s);

    public static string? ArtFor(string label) =>
        WheelConfigLoader.ArtFor(label);

    public static Color AverageColor(string imageFile) =>
        ColorHelper.AverageColor(imageFile);

    public static Color EnrichAccent(Color c) =>
        ColorHelper.EnrichAccent(c);

    public static void LogLaunch(string label) =>
        PlaytimeTracker.LogLaunch(label, GroupsRoot);

    public static string? FindWheelFor(string label) =>
        WheelConfigLoader.FindWheelFor(label);

    public static List<KeyValuePair<string, double>> TopPlaytime(int count) =>
        PlaytimeTracker.TopPlaytime(count, GroupsRoot);

    public static string HoursText(double minutes) =>
        PlaytimeTracker.HoursText(minutes);

    public static List<List<ItemConfig>> SplitPages(List<ItemConfig> items, out int perPage) =>
        WheelPaginator.SplitPages(items, out perPage);

    public static Color AccentColor(string hex) =>
        ColorHelper.AccentColor(hex);

    public static void SortNatural(List<ItemConfig> items) =>
        WheelConfigLoader.SortNatural(items);

    public static string? ShortcutTarget(string lnkPath) =>
        ShortcutResolver.Resolve(lnkPath);

    public static bool IsHelperExecutable(string exePath) =>
        ProcessLauncher.IsHelperExecutable(exePath);

    public static string? FindExecutableInFolder(string dir) =>
        ProcessLauncher.FindExecutableInFolder(dir);

    public static void Launch(ItemConfig item) =>
        ProcessLauncher.Launch(item);

    public static void MessageBox(string message, bool warning)
    {
        System.Windows.MessageBox.Show(
            message,
            "Radial Launcher",
            System.Windows.MessageBoxButton.OK,
            warning ? System.Windows.MessageBoxImage.Warning : System.Windows.MessageBoxImage.Information);
    }

    private static readonly List<System.Windows.Media.MediaPlayer> _sounds = new();

    public static void PlaySound(string file)
    {
        if (!UITheme.Cur.Sounds || string.IsNullOrEmpty(file)) return;
        try
        {
            string p = file;
            if (!Path.IsPathRooted(p)) p = Path.Combine(GroupsRoot, p);
            if (!File.Exists(p)) return;
            var m = new System.Windows.Media.MediaPlayer();
            m.Open(new Uri(p));
            m.Volume = 0.6;
            m.Play();
            _sounds.Add(m);
            if (_sounds.Count > 8) _sounds.RemoveRange(0, _sounds.Count - 8);
        }
        catch { }
    }
}
