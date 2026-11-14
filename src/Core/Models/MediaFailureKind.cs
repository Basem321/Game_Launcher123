namespace RadialLauncher.Core.Models;

/// <summary>Classifies media lookup failure kinds and their retention TTLs.</summary>
public enum MediaFailureKind
{
    NotFound,      // provider answered, but no qualifying match -> cached 7 days
    NetworkError,  // connection / timeout / 5xx -> cached 24 hours
    RateLimited,   // 429 -> cached 24 hours
    InvalidKey,    // 401 / 403 -> cached 24 hours (cleared on key change)
    NotAGame       // Steam AND IGDB both answered "unknown" -> dropped for 30 days
}
