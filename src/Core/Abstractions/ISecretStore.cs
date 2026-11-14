#nullable enable

namespace RadialLauncher.Core.Abstractions;

/// <summary>Stores and retrieves encrypted application secrets (API keys, tokens).</summary>
public interface ISecretStore
{
    string? GetSecret(string key);
    void SetSecret(string key, string? value);
}
