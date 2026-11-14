#nullable enable
using System;
using System.Collections.Generic;
using RadialLauncher.Core.Naming;

namespace RadialLauncher.Core.Models;

/// <summary>Query parameters for resolving game media.</summary>
public class MediaQuery
{
    public string Title { get; set; } = "";
    public string? SteamAppId { get; set; }
    public string? LocalIconPath { get; set; }
    public string? UniqueId { get; set; }
    public IReadOnlyList<NameCandidate> Candidates { get; set; } = Array.Empty<NameCandidate>();
    public OverrideEntry? Override { get; set; }
    public object? Trace { get; set; }
}
