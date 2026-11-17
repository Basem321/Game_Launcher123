#nullable enable
using System.Collections.Generic;

namespace RadialLauncher.Core.Models;

public class ItemConfig
{
    public string? Label;
    public string? Path;
    public string? IconPath;
    public string? Args;
    public string? WorkingDir;
    public string? Wheel;                    // open this sub-wheel instead of launching
    public string? Date;                     // release date (yyyy-MM-dd when known)
    public string? Desc;                     // short description
    public string? Universe;                 // multiverse tag on franchise primaries
    public List<ItemConfig>? Franchise;      // rest of the game series (pop-out slices)
    public string? SteamAppId;
    public string? Source;
    public string? UniqueId;
    public string? MediaLookupName;
    public string? ExePath;
    public string? Genre;
}
