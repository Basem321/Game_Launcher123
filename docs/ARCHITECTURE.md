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

## 5. Mascot overlay spike (Stage A)

- `--mascot-spike` creates a 760×760 `WebView2CompositionControl` over the wheel.
  It sets an RGBA transparent background before initialization and has
  `IsHitTestVisible=false`; the normal launcher path does not create this spike.
- `WebViewEnvironmentProvider` is shared by `HeroCardView` and the mascot control,
  so both use the same `CoreWebView2Environment` and `%APPDATA%\RadialLauncher\WebView2`
  user-data folder. The mascot control maps only `mascot.local` to
  `assets/web/mascot`; navigation to other hosts is canceled.
- `mascot.html` uses transparent HTML/CSS and a restrictive CSP. Three.js, the GLB,
  its definition, and loader modules all load from local files; the page has no
  external network dependency.
- Stage A messages are JS→C# only: `{type:"mascot.ready",loadMs:number}`;
  `{type:"mascot.metrics",fps:number,triangles:number}`;
  `{type:"mascot.error",message:string}`. The existing `hero.local` page and its
  `updateHero`/`stopVideo` messages are unchanged. The full animation bridge is
  deferred until the later mascot implementation phase.
- `--mascot-spike-disable-webgl` tests the renderer failure path using a separate
  temporary WebView profile. The overlay hides after an error; the wheel remains.
- The project targets `net8.0-windows10.0.17763.0` because the composition control
  needs the Windows SDK projection assembly at runtime. Microsoft documents the
  control as a WPF composition surface; its implementation uses graphics capture,
  which can reduce frame rate and does not display DRM-protected content:
  [WPF WebView2 guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/platforms/wpf),
  [control remarks](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.wpf.webview2compositioncontrol).
