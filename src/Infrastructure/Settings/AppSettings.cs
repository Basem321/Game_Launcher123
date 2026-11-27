#nullable enable
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RadialLauncher;

public class AppSettings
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

    public bool HasMediaProxy => Uri.TryCreate(NormalizeProxyUrl(MediaProxyUrl), UriKind.Absolute, out Uri? _);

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
                IgdbClientSecret = UnprotectString(value);
                if (!string.IsNullOrWhiteSpace(IgdbClientSecret)) IgdbCredentialsConfigured = true;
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
                SteamGridDbApiKey = UnprotectString(value);
                if (!string.IsNullOrWhiteSpace(SteamGridDbApiKey)) SteamGridDbKeyConfigured = true;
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

    private static readonly string SettingsFile = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "RadialLauncher", "settings.json");

    private static AppSettings? _instance;
    private static readonly object _lock = new();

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

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(SettingsFile))
            {
                string json = File.ReadAllText(SettingsFile);
                var settings = JsonSerializer.Deserialize<AppSettings>(json);
                if (settings != null)
                {
                    LoadKeyFile(settings);
                    ApplyDefaults(settings);
                    return settings;
                }
            }
        }
        catch { }
        var fallback = new AppSettings();
        LoadKeyFile(fallback);
        ApplyDefaults(fallback);
        return fallback;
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

    private static void LoadKeyFile(AppSettings settings)
    {
        try
        {
            string path = Path.Combine(Path.GetDirectoryName(SettingsFile)!, "keys.json");
            if (!File.Exists(path)) return;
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
                if (!string.IsNullOrWhiteSpace(id)) settings.IgdbClientId = id;
                string secret = Read("igdbclientsecret", "twitchclientsecret", "clientsecret");
                if (!string.IsNullOrWhiteSpace(secret))
                {
                    settings.IgdbClientSecret = secret;
                    settings.IgdbCredentialsConfigured = true;
                }
            }
            if (!settings.SteamGridDbKeyConfigured)
            {
                string key = Read("steamgriddbapikey", "steamgriddbkey", "apikey", "key");
                if (!string.IsNullOrWhiteSpace(key))
                {
                    settings.SteamGridDbApiKey = key;
                    settings.SteamGridDbKeyConfigured = true;
                }
            }
        }
        catch { }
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

    public bool Save()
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

                string? dir = Path.GetDirectoryName(SettingsFile);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                    Directory.CreateDirectory(dir);

                string json = JsonSerializer.Serialize(this, new JsonSerializerOptions
                {
                    WriteIndented = true,
                    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
                });
                File.WriteAllText(SettingsFile, json);
                return true;
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"Failed to save settings: {ex.Message}");
                return false;
            }
        }
    }

    public bool HasIgdbCredentials =>
        !string.IsNullOrWhiteSpace(IgdbClientId) && !string.IsNullOrWhiteSpace(IgdbClientSecret);

    public bool HasSteamGridDbKey => !string.IsNullOrWhiteSpace(SteamGridDbApiKey);

    // ------------------------------------------------------------------
    // DPAPI Local Encryption (CryptProtectData / CryptUnprotectData)
    // ------------------------------------------------------------------
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DATA_BLOB
    {
        public int cbData;
        public IntPtr pbData;
    }

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CryptProtectData(
        ref DATA_BLOB pDataIn,
        string? szDataDescr,
        IntPtr pOptionalEntropy,
        IntPtr pvReserved,
        IntPtr pPromptStruct,
        int dwFlags,
        ref DATA_BLOB pDataOut);

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool CryptUnprotectData(
        ref DATA_BLOB pDataIn,
        IntPtr ppszDataDescr,
        IntPtr pOptionalEntropy,
        IntPtr pvReserved,
        IntPtr pPromptStruct,
        int dwFlags,
        ref DATA_BLOB pDataOut);

    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr hMem);

    public static string ProtectString(string plainText)
    {
        if (string.IsNullOrEmpty(plainText)) return "";
        byte[] plainBytes = Encoding.UTF8.GetBytes(plainText);
        DATA_BLOB inBlob = new DATA_BLOB();
        DATA_BLOB outBlob = new DATA_BLOB();
        IntPtr inPtr = Marshal.AllocHGlobal(plainBytes.Length);
        try
        {
            Marshal.Copy(plainBytes, 0, inPtr, plainBytes.Length);
            inBlob.cbData = plainBytes.Length;
            inBlob.pbData = inPtr;
            if (CryptProtectData(ref inBlob, "IGDB_SECRET", IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 1 /* CRYPTPROTECT_UI_FORBIDDEN */, ref outBlob))
            {
                byte[] outBytes = new byte[outBlob.cbData];
                Marshal.Copy(outBlob.pbData, outBytes, 0, outBlob.cbData);
                LocalFree(outBlob.pbData);
                return Convert.ToBase64String(outBytes);
            }
        }
        catch { }
        finally
        {
            Marshal.FreeHGlobal(inPtr);
        }
        return plainText;
    }

    public static string UnprotectString(string cipherText)
    {
        if (string.IsNullOrEmpty(cipherText)) return "";
        byte[] cipherBytes;
        try
        {
            cipherBytes = Convert.FromBase64String(cipherText);
        }
        catch
        {
            return cipherText;
        }

        DATA_BLOB inBlob = new DATA_BLOB();
        DATA_BLOB outBlob = new DATA_BLOB();
        IntPtr inPtr = Marshal.AllocHGlobal(cipherBytes.Length);
        try
        {
            Marshal.Copy(cipherBytes, 0, inPtr, cipherBytes.Length);
            inBlob.cbData = cipherBytes.Length;
            inBlob.pbData = inPtr;
            if (CryptUnprotectData(ref inBlob, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, 1 /* CRYPTPROTECT_UI_FORBIDDEN */, ref outBlob))
            {
                byte[] outBytes = new byte[outBlob.cbData];
                Marshal.Copy(outBlob.pbData, outBytes, 0, outBlob.cbData);
                LocalFree(outBlob.pbData);
                return Encoding.UTF8.GetString(outBytes);
            }
        }
        catch { }
        finally
        {
            Marshal.FreeHGlobal(inPtr);
        }
        return cipherText;
    }
}
