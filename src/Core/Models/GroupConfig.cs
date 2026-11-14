#nullable enable
using System.Collections.Generic;

namespace RadialLauncher.Core.Models;

public class GroupConfig
{
    public string? Name;
    public string? IconPath;
    public string? Accent = "#FF7A2E";
    public string? Theme;
    public string? Source;
    public string? Center;                   // "gamble" | "back" | null (close)
    public List<ItemConfig> Items = new List<ItemConfig>();
}
