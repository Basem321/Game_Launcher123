using System;

namespace RadialLauncher
{
    /// <summary>
    /// Adds/removes the "Open Radial Menu" right-click entry under the
    /// current user's registry (HKCU), so no admin rights are needed.
    /// </summary>
    internal static class ShellIntegration
    {
        const string KeyFolder = "Software\\Classes\\Directory\\shell\\RadialLauncher";
        const string KeyFolderBackground = "Software\\Classes\\Directory\\Background\\shell\\RadialLauncher";
        const string KeyShortcut = "Software\\Classes\\lnkfile\\shell\\RadialLauncher";
        const string MenuText = "Open Radial Menu";

        public static void Install(string exePath)
        {
            try
            {
                WriteEntry(KeyFolder, exePath, "\"{0}\" \"--open\" \"%1\"");
                WriteEntry(KeyFolderBackground, exePath, "\"{0}\" \"--open\" \"%V\"");
                WriteEntry(KeyShortcut, exePath, "\"{0}\" \"--open\" \"%1\"");
                Config.MessageBox(
                    "Radial menu installed!\n\n" +
                    "Right-click any folder (or empty space inside one, or the desktop) and choose \"" + MenuText + "\".\n" +
                    "Shortcuts get the entry too \u2014 wheel icons on the desktop work that way.\n\n" +
                    "Tip: drop a radial.json file into a folder to control exactly which items appear.", false);
            }
            catch (Exception ex)
            {
                Config.MessageBox("Install failed:\n" + ex.Message, true);
            }
        }

        public static void Uninstall()
        {
            try
            {
                DeleteEntry(KeyFolder);
                DeleteEntry(KeyFolderBackground);
                DeleteEntry(KeyShortcut);
                Config.MessageBox("Radial menu removed from the right-click menu.", false);
            }
            catch (Exception ex)
            {
                Config.MessageBox("Uninstall failed:\n" + ex.Message, true);
            }
        }

        // Silent registry-only install, used by the group generator.
        public static void InstallKeysOnly()
        {
            string exePath = null;
            try { exePath = Environment.ProcessPath ?? AppContext.BaseDirectory; }
            catch { }
            if (string.IsNullOrEmpty(exePath)) return;
            WriteEntry(KeyFolder, exePath, "\"{0}\" \"--open\" \"%1\"");
            WriteEntry(KeyFolderBackground, exePath, "\"{0}\" \"--open\" \"%V\"");
            WriteEntry(KeyShortcut, exePath, "\"{0}\" \"--open\" \"%1\"");
        }

        internal static void DeleteAllKeys()
        {
            DeleteEntry(KeyFolder);
            DeleteEntry(KeyFolderBackground);
            DeleteEntry(KeyShortcut);
        }

        static void WriteEntry(string key, string exePath, string commandFormat)
        {
            Microsoft.Win32.RegistryKey k = Microsoft.Win32.Registry.CurrentUser.CreateSubKey(key);
            if (k == null) throw new InvalidOperationException("Could not create registry key " + key);
            using (k)
            {
                k.SetValue(null, MenuText);
                k.SetValue("Icon", exePath);
                using (Microsoft.Win32.RegistryKey cmd = k.CreateSubKey("command"))
                {
                    cmd.SetValue(null, string.Format(commandFormat, exePath));
                }
            }
        }

        static void DeleteEntry(string key)
        {
            Microsoft.Win32.Registry.CurrentUser.DeleteSubKeyTree(key, false);
        }
    }
}
