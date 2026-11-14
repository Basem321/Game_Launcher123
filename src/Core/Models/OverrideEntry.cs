namespace RadialLauncher.Core.Models;

/// <summary>Manual user match override for a game entry.</summary>
public class OverrideEntry
{
    public string AppId { get; set; } = "";
    public string DisplayName { get; set; } = "";
    public string IgdbGameId { get; set; } = "";
    public string SteamGridDbGameId { get; set; } = "";
}
