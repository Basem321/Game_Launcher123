#nullable enable
using System;
using RadialLauncher.App;

namespace RadialLauncher;

/// <summary>Application entry point delegating execution to CompositionRoot.</summary>
public static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        return CompositionRoot.Current.Run(args);
    }
}
