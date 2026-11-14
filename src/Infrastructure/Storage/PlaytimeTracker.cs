#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>Tracks game playtimes, launch history for Gaming Wrapped, and calculates top played titles.</summary>
public static class PlaytimeTracker
{
    private static Dictionary<string, double>? _playtime;
    private static Dictionary<string, double>? _normPlaytime;

    public static Dictionary<string, double> GetPlaytime(string groupsRoot)
    {
        if (_playtime == null)
        {
            _playtime = new Dictionary<string, double>(StringComparer.OrdinalIgnoreCase);
            try
            {
                string f = Path.Combine(groupsRoot, "_playtime.json");
                if (File.Exists(f))
                {
                    object? o = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(f));
                    if (o is Dictionary<string, object> d)
                    {
                        foreach (var p in d)
                        {
                            try { _playtime[p.Key] = Convert.ToDouble(p.Value); } catch { }
                        }
                    }
                }
            }
            catch { }
        }
        return _playtime;
    }

    public static double MinutesFor(string? label, string groupsRoot)
    {
        if (string.IsNullOrEmpty(label)) return 0;
        var playtime = GetPlaytime(groupsRoot);
        if (playtime.Count == 0) return 0;

        string k = label.Trim().ToLowerInvariant();
        if (playtime.TryGetValue(k, out double m)) return m;

        foreach (var p in playtime)
        {
            if (p.Key.Contains(k) || k.Contains(p.Key)) return p.Value;
        }

        string nk = NormalizeKey(label);
        if (nk.Length == 0) return 0;

        var norm = GetNormPlaytime(groupsRoot);
        if (norm.TryGetValue(nk, out m)) return m;

        foreach (var p in norm)
        {
            if (p.Key.Contains(nk) || nk.Contains(p.Key)) return p.Value;
        }

        return 0;
    }

    private static Dictionary<string, double> GetNormPlaytime(string groupsRoot)
    {
        if (_normPlaytime == null)
        {
            _normPlaytime = new Dictionary<string, double>();
            foreach (var p in GetPlaytime(groupsRoot))
                _normPlaytime[NormalizeKey(p.Key)] = p.Value;
        }
        return _normPlaytime;
    }

    public static string NormalizeKey(string? s)
    {
        if (string.IsNullOrEmpty(s)) return "";
        var sb = new StringBuilder(s.Length);
        foreach (char c in s.ToLowerInvariant())
        {
            if (char.IsLetterOrDigit(c)) sb.Append(c);
        }
        return sb.ToString();
    }

    public static void LogLaunch(string? label, string groupsRoot)
    {
        if (string.IsNullOrEmpty(label)) return;
        try
        {
            string logPath = Path.Combine(groupsRoot, "_launches.json");
            var log = new Dictionary<string, object>();
            if (File.Exists(logPath))
            {
                try
                {
                    object? o = new JavaScriptSerializer().DeserializeObject(File.ReadAllText(logPath));
                    if (o is Dictionary<string, object> d) log = d;
                }
                catch { }
            }

            var countsD = log.TryGetValue("counts", out var cObj) && cObj is Dictionary<string, object> cd
                ? cd
                : new Dictionary<string, object>();

            string k = label.ToLowerInvariant();
            double cnt = 0;
            if (countsD.TryGetValue(k, out var val))
            {
                try { cnt = Convert.ToDouble(val); } catch { }
            }
            countsD[k] = cnt + 1;
            log["counts"] = countsD;

            var months = log.TryGetValue("months", out var mObj) && mObj is Dictionary<string, object> md
                ? md
                : new Dictionary<string, object>();

            string monthKey = DateTime.Now.ToString("yyyy-MM");
            double mc = 0;
            if (months.TryGetValue(monthKey, out var mval))
            {
                try { mc = Convert.ToDouble(mval); } catch { }
            }
            months[monthKey] = mc + 1;
            log["months"] = months;

            File.WriteAllText(logPath, new JavaScriptSerializer().Serialize(log));
        }
        catch { }
    }

    public static List<KeyValuePair<string, double>> TopPlaytime(int count, string groupsRoot)
    {
        var list = new List<KeyValuePair<string, double>>();
        foreach (var p in GetPlaytime(groupsRoot))
        {
            if (p.Value > 0) list.Add(new KeyValuePair<string, double>(p.Key, p.Value));
        }
        list.Sort((a, b) => b.Value.CompareTo(a.Value));
        if (list.Count > count) list = list.GetRange(0, count);
        return list;
    }

    public static string HoursText(double minutes)
    {
        double h = minutes / 60.0;
        if (h >= 10) return h.ToString("0") + " h";
        return h.ToString("0.0") + " h";
    }
}
