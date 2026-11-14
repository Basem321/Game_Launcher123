#nullable enable
namespace RadialLauncher.Core.Models;

/// <summary>Result of resolving a game name to a Steam AppID.</summary>
public record ResolutionResult(
    string? AppId,
    string DisplayName,
    double Confidence,
    string Method
);
