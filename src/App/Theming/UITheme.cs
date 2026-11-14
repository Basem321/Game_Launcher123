#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher.App.Theming;

/// <summary>Theme settings defining wheel visual metrics, fonts, accents, and sound toggles.</summary>
public class UITheme
{
    public static UITheme Cur = new UITheme();

    public static void Load(string? groupsRoot = null)
    {
        try
        {
            string root = groupsRoot ?? Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Game Groups");
            string file = Path.Combine(root, "theme.json");
            if (!File.Exists(file)) return;

            JavaScriptSerializer ser = new JavaScriptSerializer();
            object? o = ser.DeserializeObject(File.ReadAllText(file));
            if (o is not Dictionary<string, object> d) return;

            UITheme t = new UITheme();
            Num(d, "centerRadius", ref t.CenterRadius);
            Num(d, "innerGap", ref t.InnerGap);
            Num(d, "slicePad", ref t.SlicePad);
            Num(d, "tileSize", ref t.TileSize);
            Num(d, "animSpeed", ref t.AnimSpeed);
            Num(d, "openEase", ref t.OpenEase);
            if (t.OpenEase < 1.5) t.OpenEase = 1.5;
            Num(d, "fontScale", ref t.FontScale);
            Num(d, "dimAlpha", ref t.DimAlpha);
            t.FontFamily = Str(d, "fontFamily") ?? t.FontFamily;
            t.Accent = Str(d, "accent") ?? t.Accent;
            if (d.TryGetValue("adaptive", out var b)) t.Adaptive = ValueBool(b);
            if (d.TryGetValue("sounds", out b)) t.Sounds = ValueBool(b);
            t.OpenSound = Str(d, "openSound");
            t.DiceSound = Str(d, "diceSound");
            Cur = t;
        }
        catch { }
    }

    private static void Num(Dictionary<string, object> d, string k, ref double f)
    {
        if (d.TryGetValue(k, out var v) && v != null)
        {
            try { f = Convert.ToDouble(v); } catch { }
        }
    }

    private static string? Str(Dictionary<string, object> d, string k)
    {
        if (d.TryGetValue(k, out var v) && v != null) return v.ToString();
        return null;
    }

    private static bool ValueBool(object? o)
    {
        if (o is bool b) return b;
        return o != null && o.ToString()!.Equals("true", StringComparison.OrdinalIgnoreCase);
    }

    // defaults (all customisable by Theme Studio)
    public double CenterRadius = 82;
    public double InnerGap = 10;
    public double SlicePad = 1.6;
    public double TileSize = 50;
    public double AnimSpeed = 1;
    public double OpenEase = 3;
    public double FontScale = 1;
    public double DimAlpha = 0.48;
    public string FontFamily = "Segoe UI";
    public string? Accent;               // "auto" colour override, null = per-group accent
    public bool Adaptive = true;        // recolour by hovered game's artwork
    public bool Sounds = true;
    public string? OpenSound;           // path to .wav (relative to Game Groups or absolute)
    public string? DiceSound;
}
