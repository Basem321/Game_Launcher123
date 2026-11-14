#nullable enable
using System;

namespace RadialLauncher.Infrastructure.Windows;

/// <summary>Resolves Windows shortcut (.lnk) files to their real target paths via Windows Script Host.</summary>
public static class ShortcutResolver
{
    public static string? Resolve(string lnkPath)
    {
        try
        {
            Type? t = Type.GetTypeFromProgID("WScript.Shell");
            if (t == null) return null;
            object? shell = Activator.CreateInstance(t);
            if (shell == null) return null;

            object? shortcut = t.InvokeMember("CreateShortcut",
                System.Reflection.BindingFlags.InvokeMethod, null, shell,
                new object[] { lnkPath });
            if (shortcut == null) return null;

            string? target = (string?)shortcut.GetType().InvokeMember("TargetPath",
                System.Reflection.BindingFlags.GetProperty, null, shortcut, null);
            if (target != null && target.Length == 0) return null;
            return target;
        }
        catch { return null; }
    }
}
