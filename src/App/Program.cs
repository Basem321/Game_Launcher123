#nullable enable
using System;
using RadialLauncher.App;
using RadialLauncher.Discovery;

namespace RadialLauncher;

/// <summary>Application entry point delegating execution to CompositionRoot.</summary>
public static class Program
{
    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Length > 0 && string.Equals(args[0], "--discovery-snapshot", StringComparison.Ordinal))
            return args.Length == 1 ? DiscoverySnapshotRunner.Run() : 2;
        return CompositionRoot.Current.Run(args);
    }
}
