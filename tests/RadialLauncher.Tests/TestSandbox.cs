#nullable enable
using System;
using System.IO;

namespace RadialLauncher.Tests;

internal static class TestSandbox
{
    public static string RepoRoot
    {
        get
        {
            string dir = AppContext.BaseDirectory;
            for (int i = 0; i < 8; i++)
            {
                if (File.Exists(Path.Combine(dir, "RadialLauncher.csproj")))
                    return dir;
                dir = Directory.GetParent(dir)!.FullName;
            }
            return Directory.GetCurrentDirectory();
        }
    }

    public static string CreateDir(string category) =>
        Path.Combine(RepoRoot, "artifacts", "test-data", "unit", category, Guid.NewGuid().ToString("N"));

    public static string CreateFile(string category, string fileName)
    {
        string dir = CreateDir(category);
        Directory.CreateDirectory(dir);
        return Path.Combine(dir, fileName);
    }
}
