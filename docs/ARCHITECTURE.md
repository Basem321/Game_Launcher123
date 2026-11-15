# Radial Launcher Architecture

## 1. Layer Hierarchy

```mermaid
flowchart TD
    App[App / Views / Theming] --> Discovery[Discovery]
    App --> Media[Media]
    App --> Infrastructure[Infrastructure]
    App --> Core[Core: Models & Abstractions]

    Discovery --> Core
    Media --> Core
    Infrastructure --> Core

    style Core fill:#1f2937,stroke:#3b82f6,color:#fff
    style Discovery fill:#1f2937,stroke:#10b981,color:#fff
    style Media fill:#1f2937,stroke:#8b5cf6,color:#fff
    style Infrastructure fill:#1f2937,stroke:#f59e0b,color:#fff
    style App fill:#1f2937,stroke:#ef4444,color:#fff
```

### Dependency Rules (Enforced by ArchitectureGuardTests)
- **Core**: Pure logic and contracts. Never references WPF, `System.Drawing`, or `Microsoft.Win32.Registry`.
- **Discovery**: Discovers local installed games. Only depends on Core.
- **Media**: Resolves metadata, covers, and trailers. Returns URLs/bytes; never exposes WPF UI elements.
- **Infrastructure**: Storage, OS integration, Audio, DPAPI encryption, and Windows APIs.
- **App**: CompositionRoot, WPF Views, WebView2 bridge, and Navigation.

---

## 2. End-to-End Data Pipeline

```
[Installed Games on Disk]
          ↓
[Discovery: 10 Providers] → [Core: NameCleaner / NameNormalizer]
          ↓
[Core: DetectedGame] → [Infrastructure: Storage / library.json]
          ↓
[Core: MediaQuery] → [Media: MediaResolver Pipeline (Steam → Proxy → IGDB → SGDB → Wiki → Local)]
          ↓
[Core: MediaResult] → [App: RadialWindow / WheelView / HeroCardView / hero.html]
```

---

## 3. "Where Do I Add X?" Quick Reference

| To Add... | Put it in... | Implement / Inherit... |
|---|---|---|
| **New game launcher / store** | `src/Discovery/Providers/` | Implement `IGameProvider` |
| **New media / metadata source** | `src/Media/Sources/` | Implement `IMediaSource`, register in `CompositionRoot` |
| **New pure domain model** | `src/Core/Models/` | Clean C# model / record |
| **New abstraction / contract** | `src/Core/Abstractions/` | Minimal C# interface (≤ 3 methods) |
| **New configuration setting** | `src/Infrastructure/Settings/` | Add to `AppSettings.cs` |
| **New audio / voice capability** | `src/Infrastructure/Audio/` | `SoundService.cs` or `VoiceCommandService.cs` |
| **New UI screen / dialog** | `src/App/Views/` | WPF Code-only Window / Control |

---

## 4. Invariant Contracts

1. **User Data Compatibility**: File names and schemas in `%APPDATA%\RadialLauncher\` (`library.json`, `overrides.json`, `cache_failures.json`, `keys.json`, `Cache\cache.json`) are immutable.
2. **WebView2 Message Contract**: Message shapes between C# and `assets/web/hero.html` (`updateHero`, `stopVideo`, `{type: "fullscreen", value: bool}`) must remain identical.
3. **No Heavy Frameworks**: Constructor injection via `CompositionRoot`. No MediatR, Prism, or DI containers.
4. **Secret Privacy**: API keys reside only in untracked `Secrets.cs` or DPAPI encrypted storage.
