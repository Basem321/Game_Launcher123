using System;
using System.Collections.Generic;
using System.IO;

namespace RadialLauncher.Discovery.Support;

public static class DriveHelper
{
    /// <summary>
    /// Returns root paths of all fixed drives (C:\, D:\, etc.)
    /// </summary>
    public static IReadOnlyList<string> GetFixedDriveRoots()
    {
        var roots = new List<string>();
        try
        {
            foreach (var drive in DriveInfo.GetDrives())
            {
                try
                {
                    if (drive.DriveType == DriveType.Fixed && drive.IsReady)
                    {
                        roots.Add(drive.RootDirectory.FullName);
                    }
                }
                catch
                {
                    // Skip inaccessible drives
                }
            }
        }
        catch
        {
            // Fallback: just return C:\
            var cRoot = Path.GetPathRoot(Environment.GetFolderPath(Environment.SpecialFolder.System));
            if (!string.IsNullOrEmpty(cRoot))
                roots.Add(cRoot);
        }
        return roots;
    }

    /// <summary>
    /// Checks if a folder exists on any fixed drive, returns all found paths.
    /// e.g. FindFolderOnAllDrives("XboxGames") checks C:\XboxGames, D:\XboxGames, etc.
    /// </summary>
    public static IReadOnlyList<string> FindFolderOnAllDrives(string folderName)
    {
        var found = new List<string>();
        foreach (var root in GetFixedDriveRoots())
        {
            try
            {
                var path = Path.Combine(root, folderName);
                if (Directory.Exists(path))
                    found.Add(path);
            }
            catch
            {
                // Skip inaccessible
            }
        }
        return found;
    }
}
