#nullable enable
using System;
using System.Diagnostics;
using System.IO;
using System.Text.Json;
using System.Text.Json.Serialization;
using RadialLauncher.Core.Abstractions;
using RadialLauncher.Infrastructure.Storage;

namespace RadialLauncher;

public partial class AppSettings
{
    // Built-in default credentials (per owner request they ship with the app).
    // A value saved in %APPDATA%\RadialLauncher\settings.json or keys.json always wins over these.
    public static readonly string DefaultIgdbClientId = Secrets.DefaultIgdbClientId;
    public static readonly string DefaultIgdbClientSecret = Secrets.DefaultIgdbClientSecret;
    public static readonly string DefaultSteamGridDbApiKey = Secrets.DefaultSteamGridDbApiKey;

    // Whether the user has stored their own credentials in settings.json / keys.json.
    // False => the built-in defaults above are used.
    [JsonPropertyName("IgdbCredentialsConfigured")]
    public bool IgdbCredentialsConfigured { get; set; }

    [JsonPropertyName("SteamGridDbKeyConfigured")]
    public bool SteamGridDbKeyConfigured { get; set; }

    public string IgdbClientId { get; set; } = "";

    [JsonIgnore]
    public string IgdbClientSecret { get; set; } = "";

    [JsonIgnore]
    public string SteamGridDbApiKey { get; set; } = "";

    // Optional media proxy base URL (e.g. a Cloudflare Worker). Empty = disabled.
    public string MediaProxyUrl { get; set; } = "";

    // UI sound effects (hover ticks / launch click). Default: on at a low level.
    [JsonPropertyName("SoundsEnabled")]
    public bool SoundsEnabled { get; set; } = true;

    [JsonPropertyName("SoundVolume")]
    public double SoundVolume { get; set; } = 0.7;

    // Appearance settings (Feature toggles, default enabled)
    [JsonPropertyName("AccentColors")]
    public bool AccentColors { get; set; } = true;

    [JsonPropertyName("SlideArtwork")]
    public bool SlideArtwork { get; set; } = true;

    [JsonPropertyName("SpinEnabled")]
    public bool SpinEnabled { get; set; } = true;

    [JsonPropertyName("MascotAnimationEnabled")]
    public bool MascotAnimationEnabled { get; set; } = true;

    [JsonPropertyName("MascotEasterEggVoice")]
    public bool MascotEasterEggVoice { get; set; } = false;

    /// <summary>When enabled, the launcher notifies RadialGuard on game launch/exit (default: off).</summary>
    [JsonPropertyName("GameGuardEnabled")]
    public bool GameGuardEnabled { get; set; } = false;

    public bool HasMediaProxy =>
        Uri.TryCreate(NormalizeProxyUrl(MediaProxyUrl), UriKind.Absolute, out Uri? uri) &&
        (uri.Scheme == Uri.UriSchemeHttp || uri.Scheme == Uri.UriSchemeHttps);

    public static string NormalizeProxyUrl(string? value)
    {
        string trimmed = (value ?? "").Trim();
        if (trimmed.Length == 0) return "";
        return trimmed.EndsWith("/", StringComparison.Ordinal) ? trimmed : trimmed + "/";
    }

    /// <summary>Redacts a secret for logs/diagnostics: only the last 4 characters stay visible.</summary>
    public static string MaskSecret(string? secret)
    {
        if (string.IsNullOrWhiteSpace(secret)) return "(empty)";
        string trimmed = secret.Trim();
        return trimmed.Length <= 4 ? "****" : "****" + trimmed[^4..];
    }

    [JsonPropertyName("IgdbClientSecretEncrypted")]
    public string? IgdbClientSecretEncrypted
    {
        get => ProtectString(IgdbClientSecret);
        set
        {
            if (!string.IsNullOrEmpty(value))
            {
                try
                {
                    IgdbClientSecret = UnprotectString(value);
                    if (!string.IsNullOrWhiteSpace(IgdbClientSecret)) IgdbCredentialsConfigured = true;
                }
                catch (System.Security.Cryptography.CryptographicException error)
                {
                    IgdbClientSecret = "";
                    Trace.TraceError($"Could not decrypt stored IGDB secret: {error.Message}");
                }
            }
        }
    }

    [JsonPropertyName("IgdbClientSecret")]
    public string? LegacyIgdbClientSecret
    {
        get => null; // Never write plaintext back
        set
        {
            if ((string.IsNullOrEmpty(IgdbClientSecret) || !IgdbCredentialsConfigured) &&
                !string.IsNullOrEmpty(value))
            {
                IgdbClientSecret = value;
                IgdbCredentialsConfigured = true;
            }
        }
    }

    [JsonPropertyName("SteamGridDbApiKeyEncrypted")]
    public string? SteamGridDbApiKeyEncrypted
    {
        get => ProtectString(SteamGridDbApiKey);
        set
        {
            if (!string.IsNullOrEmpty(value))
            {
                try
                {
                    SteamGridDbApiKey = UnprotectString(value);
                    if (!string.IsNullOrWhiteSpace(SteamGridDbApiKey)) SteamGridDbKeyConfigured = true;
                }
                catch (System.Security.Cryptography.CryptographicException error)
                {
                    SteamGridDbApiKey = "";
                    Trace.TraceError($"Could not decrypt stored SteamGridDB key: {error.Message}");
                }
            }
        }
    }

    [JsonPropertyName("SteamGridDbApiKey")]
    public string? LegacySteamGridDbApiKey
    {
        get => null;
        set
        {
            if ((string.IsNullOrEmpty(SteamGridDbApiKey) || !SteamGridDbKeyConfigured) &&
                !string.IsNullOrEmpty(value))
            {
                SteamGridDbApiKey = value;
                SteamGridDbKeyConfigured = true;
            }
        }
    }

    private static string SettingsFile(IAppPaths? paths = null) =>
        Path.Combine((paths ?? AppPaths.Default).AppDataDir, "settings.json");

    private static AppSettings? _instance;
    private static readonly object _lock = new();
    private bool _blockSaveUntilCorruptSettingsAreBackedUp;

    public static AppSettings Current
    {
        get
        {
            if (_instance == null)
            {
                lock (_lock)
                {
                    if (_instance == null)
                        _instance = Load();
                }
            }
            return _instance;
        }
    }

    public static AppSettings Load(IAppPaths? paths = null)
    {
        string settingsFile = SettingsFile(paths);
        try
        {
            if (File.Exists(settingsFile))
            {
                string json = File.ReadAllText(settingsFile);
                var settings = JsonSerializer.Deserialize<AppSettings>(json);
                if (settings != null)
                {
                    bool migrateKeys = LoadKeyFile(settings, settingsFile);
                    ApplyDefaults(settings);
                    bool legacyPlaintext = HasLegacyPlaintextCredentials(json);
                    if (migrateKeys || legacyPlaintext)
                        MigrateLegacyCredentials(settings, settingsFile, paths, migrateKeys);
                    return settings;
                }
                throw new JsonException("settings JSON was empty");
            }
        }
        catch (Exception error)
        {
            Trace.TraceError($"Could not load settings file '{settingsFile}': {error.Message}");
            if (File.Exists(settingsFile) && !TryBackupCorruptSettings(settingsFile))
            {
                var protectedFallback = new AppSettings
                {
                    _blockSaveUntilCorruptSettingsAreBackedUp = true
                };
                bool migrateKeys = LoadKeyFile(protectedFallback, settingsFile);
                ApplyDefaults(protectedFallback);
                if (migrateKeys)
                    MigrateLegacyCredentials(protectedFallback, settingsFile, paths, removeKeyFile: true);
                return protectedFallback;
            }
        }
        var fallback = new AppSettings();
        bool fallbackHasKeys = LoadKeyFile(fallback, settingsFile);
        ApplyDefaults(fallback);
        if (fallbackHasKeys)
            MigrateLegacyCredentials(fallback, settingsFile, paths, removeKeyFile: true);
        return fallback;
    }

    private static bool HasLegacyPlaintextCredentials(string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            if (document.RootElement.ValueKind != JsonValueKind.Object) return false;
            return document.RootElement.EnumerateObject().Any(property =>
                property.Name.Equals("IgdbClientSecret", StringComparison.OrdinalIgnoreCase) ||
                property.Name.Equals("SteamGridDbApiKey", StringComparison.OrdinalIgnoreCase));
        }
        catch
        {
            return false;
        }
    }

    private static bool TryBackupCorruptSettings(string settingsFile)
    {
        try
        {
            string backupPath = $"{settingsFile}.corrupt-{DateTime.UtcNow:yyyyMMddTHHmmssfff}-{Guid.NewGuid():N}.bak";
            File.Copy(settingsFile, backupPath, overwrite: false);
            Trace.TraceError($"Preserved unreadable settings in '{backupPath}'.");
            return true;
        }
        catch (Exception error)
        {
            Trace.TraceError($"Could not back up unreadable settings '{settingsFile}': {error.Message}");
            return false;
        }
    }

    private static void MigrateLegacyCredentials(
        AppSettings settings,
        string settingsFile,
        IAppPaths? paths,
        bool removeKeyFile)
    {
        string keyFile = Path.Combine(Path.GetDirectoryName(settingsFile)!, "keys.json");
        if (!settings.Save(paths)) return;
        if (!removeKeyFile || !File.Exists(keyFile)) return;
        try
        {
            File.Delete(keyFile);
            Trace.TraceInformation("Migrated legacy keys.json credentials into DPAPI-protected settings.");
        }
        catch (Exception error)
        {
            Trace.TraceError($"Could not remove legacy plaintext keys.json after migration: {error.Message}");
        }
    }

    /// <summary>Un-configured credentials fall back to the built-in defaults. Values the user
    /// cleared on purpose (configured + empty) stay empty.</summary>
    public static void ApplyDefaults(AppSettings settings)
    {
        if (!settings.IgdbCredentialsConfigured)
        {
            settings.IgdbClientId = DefaultIgdbClientId;
            settings.IgdbClientSecret = DefaultIgdbClientSecret;
        }
        else if (string.IsNullOrWhiteSpace(settings.IgdbClientId))
        {
            settings.IgdbClientId = DefaultIgdbClientId;
        }
        if (!settings.SteamGridDbKeyConfigured)
            settings.SteamGridDbApiKey = DefaultSteamGridDbApiKey;
    }

    private static bool LoadKeyFile(AppSettings settings, string settingsFile)
    {
        bool loadedAnyKey = false;
        try
        {
            string path = Path.Combine(Path.GetDirectoryName(settingsFile)!, "keys.json");
            if (!File.Exists(path)) return false;
            using var document = JsonDocument.Parse(File.ReadAllText(path));
            JsonElement root = document.RootElement;

            string Read(params string[] names)
            {
                if (TryReadKey(root, names, out string value)) return value;
                foreach (var property in root.EnumerateObject())
                {
                    string normalized = NormalizeKey(property.Name);
                    if ((normalized == "igdb" || normalized == "igdbcredentials" ||
                         normalized == "steamgriddb" || normalized == "twitch") &&
                        property.Value.ValueKind == JsonValueKind.Object &&
                        TryReadKey(property.Value, names, out value))
                        return value;
                }
                return "";
            }

            if (!settings.IgdbCredentialsConfigured)
            {
                string id = Read("igdbclientid", "twitchclientid", "clientid");
                if (!string.IsNullOrWhiteSpace(id))
                {
                    settings.IgdbClientId = id;
                    loadedAnyKey = true;
                }
                string secret = Read("igdbclientsecret", "twitchclientsecret", "clientsecret");
                if (!string.IsNullOrWhiteSpace(secret))
                {
                    settings.IgdbClientSecret = secret;
                    settings.IgdbCredentialsConfigured = true;
                    loadedAnyKey = true;
                }
            }
            if (!settings.SteamGridDbKeyConfigured)
            {
                string key = Read("steamgriddbapikey", "steamgriddbkey", "apikey", "key");
                if (!string.IsNullOrWhiteSpace(key))
                {
                    settings.SteamGridDbApiKey = key;
                    settings.SteamGridDbKeyConfigured = true;
                    loadedAnyKey = true;
                }
            }
        }
        catch (Exception error)
        {
            Trace.TraceError($"Could not read legacy keys.json: {error.Message}");
        }
        return loadedAnyKey;
    }

    private static bool TryReadKey(JsonElement element, string[] names, out string value)
    {
        value = "";
        if (element.ValueKind != JsonValueKind.Object) return false;
        foreach (var property in element.EnumerateObject())
        {
            string key = NormalizeKey(property.Name);
            if (Array.Exists(names, n => string.Equals(NormalizeKey(n), key, StringComparison.Ordinal)) &&
                property.Value.ValueKind == JsonValueKind.String)
            {
                value = property.Value.GetString() ?? "";
                if (!string.IsNullOrWhiteSpace(value)) return true;
            }
        }
        return false;
    }

    private static string NormalizeKey(string value) =>
        string.Concat(value.Where(char.IsLetterOrDigit)).ToLowerInvariant();

    public bool Save(IAppPaths? paths = null)
    {
        lock (_lock)
        {
            try
            {
                // Persisting means the stored values are now the source of truth.
                if (!string.IsNullOrWhiteSpace(IgdbClientId) || !string.IsNullOrWhiteSpace(IgdbClientSecret))
                    IgdbCredentialsConfigured = true;
                if (!string.IsNullOrWhiteSpace(SteamGridDbApiKey))
                    SteamGridDbKeyConfigured = true;

                string settingsFile = SettingsFile(paths);
                if (_blockSaveUntilCorruptSettingsAreBackedUp && File.Exists(settingsFile))
                {
                    Trace.TraceError($"Refusing to overwrite unreadable settings '{settingsFile}' because its backup could not be created.");
                    return false;
                }
                string? dir = Path.GetDirectoryName(settingsFile);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    Directory.CreateDirectory(dir);

                string json = JsonSerializer.Serialize(this, new JsonSerializerOptions
                {
                    WriteIndented = true,
                    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
                });
                AtomicFile.WriteAllText(settingsFile, json);
                _blockSaveUntilCorruptSettingsAreBackedUp = false;
                return true;
            }
            catch (Exception ex)
            {
                Trace.TraceError($"Failed to save settings: {ex.Message}");
                return false;
            }
        }
    }

    public bool HasIgdbCredentials =>
        !string.IsNullOrWhiteSpace(IgdbClientId) && !string.IsNullOrWhiteSpace(IgdbClientSecret);

    public bool HasSteamGridDbKey => !string.IsNullOrWhiteSpace(SteamGridDbApiKey);

}
