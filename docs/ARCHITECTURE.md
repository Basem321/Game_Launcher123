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

## 5. Mascot overlay and bridge (Stages A, C0, C, and D)

- The normal path creates no mascot resources at startup. The first Surprise Me
  request starts the existing wheel spin immediately with `NullMascotStage`, then
  prepares the WebView2 overlay asynchronously. A later request uses the mascot
  only when it is ready; an unavailable renderer or asset falls back without a crash.
  Repeated button presses are ignored while that sequence runs, and pointer movement
  cannot cancel it. Escape remains an explicit cancellation input.
- `Mascot Animation` is an optional setting, enabled by default for legacy settings.
  The null stage is selected when it is disabled, reduced motion is active, or Energy
  Saver is on. No game is launched automatically after the wheel stops.
- `MascotSpikeOverlay` is a transparent `WebView2CompositionControl`, positioned
  around the wheel and Surprise Me button, updated on resize, DPI, window movement,
  and page change. The character approaches and presses the button, then sits by the
  left rim while the wheel spins. It waves only after the selected game appears.
  It is `IsHitTestVisible=false`, `Focusable=false`, has no `Focus()` call, and browser
  accelerator keys are disabled. The app retains keyboard focus. Physical click and
  keyboard delivery was not manually verified because tests ran hidden and offscreen.
- `WebViewEnvironmentProvider` is shared with `HeroCardView`: both use the same
  `CoreWebView2Environment` and `%APPDATA%\RadialLauncher\WebView2` profile. The
  mascot maps only `mascot.local` to `assets/web/mascot`; other hosts are canceled.
- `mascot.html` uses transparent HTML/CSS and restrictive CSP. Three.js 0.186.1,
  the GLB, JSON, and local ES modules (`clip-player.js`, `step-runner.js`,
  `angry-behavior.js`, `push-behavior.js`, `render-loop.js`, `mascot-rig.js`,
  `mascot-particles.js`, and lazy `?debug=1` `debug-capture.js`) have no CDN or
  network dependency. `preview.html` is a standalone debug-only tuning page not
  loaded by the app. Runtime clip names are validated against the GLB.
- Animation uses crossfaded actions (`fadeSeconds` from `character.json`),
  distance-coupled walk speeds/strides, exponential yaw smoothing (`~0.15s`,
  `<20°`/frame), `action.time`-driven push impact with `60ms` hit-stop and
  recoil, `timeScale` clamped to `[0.8, 1.25]`, integer VSync frame pacing
  (`n = max(1, round(refreshHz / 60))`), pixel ratio ≤1.5, antialiasing off,
  and no idle render loop. Dispose releases geometries, materials, textures,
  render lists, the WebGL context, and the control; an idle stage is disposed
  after 60 seconds.
- C#→JS messages: `mascot.setup` carries `{viewport:{w,h,dpr},wheel:{cx,cy,r},button:{x,y,w,h},spinDirection}`;
  `mascot.play` carries `{step,params:{requestId}}`; `mascot.poke` triggers (or
  interrupts) the angry poke reaction; `mascot.cancelAngry` interrupts an active
  angry reaction; `mascot.abort` carries the abort step and request id;
  `mascot.dispose` ends the scene. JS→C# replies include `mascot.ready`,
  `mascot.event{name}` (`footstep|impact|appear|reach|swing|celebrate|surprise|exit|bye|angry|taunt|idleChirp`),
  `mascot.bounds{x,y,w,h,canPoke}`, `mascot.stepDone{step,requestId}`, and
  `mascot.error{message}`; metrics, phases, first-frame, and disposed are
  diagnostics. `MascotSoundMap` (`sounds.json`) resolves semantic event names to
  embedded WAVs, probabilities, cooldowns, and gates `taunt` behind
  `AppSettings.MascotEasterEggVoice`.
- `WebViewMascotStage` implements the pure Core interface; `MascotSpinWheelAdapter`
  wraps the existing wheel animator. Input cancellation, close, and stage failures
  abort the mascot and preserve the normal spin result; mouse movement and duplicate
  Surprise Me clicks do not cancel the scene. The `hero.local` page and its
  `updateHero`/`stopVideo` contracts are unchanged.
- Stage C visuals and startup data are in [docs/MASCOT-C.md](MASCOT-C.md), prior
  C0 measurements are in [docs/MASCOT-C0.md](MASCOT-C0.md), and stress/fault results
  are in [docs/MASCOT-D.md](MASCOT-D.md).
- The project targets `net8.0-windows10.0.17763.0` because the composition control
  needs the Windows SDK projection assembly at runtime. Microsoft documents the
  control as a WPF composition surface; its implementation uses graphics capture,
  which can reduce frame rate and does not display DRM-protected content:
  [WPF WebView2 guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/platforms/wpf),
  [control remarks](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.wpf.webview2compositioncontrol).

## 6. Mascot Core sequence (Stage B)

- `IMascotStage` owns the seven asynchronous choreography steps and raises `Impact`
  during `PushAsync`; `ISpinWheel` is the only wheel boundary (`StartSpin` and
  `Completed`). These contracts have no WPF or WebView2 references.
- `SpinSequence` starts the wheel once at impact, reveals immediately when the
  wheel completion task resolves, then runs React and Exit. A completed wheel
  cancels an unfinished WalkAway. Stage exceptions are contained so they cannot
  suppress the wheel result. Cancellation from any active phase calls `AbortAsync`.
- `NullMascotStage` has no visual work and raises impact immediately, preserving a
  normal spin when visuals are disabled or unavailable. The WPF integration uses it
  whenever the mascot is not ready at click time.
- `CharacterDefinition.Load` validates the shipped character definition without
  file or UI dependencies. Steps and loops refer to logical keys in `clips`, so
  actual GLB animation clip names remain data in `character.json`.
