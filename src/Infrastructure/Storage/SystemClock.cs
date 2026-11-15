#nullable enable
using System;
using RadialLauncher.Core.Abstractions;

namespace RadialLauncher.Infrastructure.Storage;

/// <summary>Standard system clock returning DateTime.UtcNow.</summary>
public class SystemClock : IClock
{
    private static SystemClock? _default;
    public static SystemClock Default => _default ??= new SystemClock();

    public DateTime UtcNow => DateTime.UtcNow;
}
