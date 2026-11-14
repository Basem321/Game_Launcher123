# Radial Launcher Refactoring Inventory & Plan

## 1. Codebase Inventory Table

| File | Lines | Public Types | Key Dependencies | Multiple Responsibilities | Proposed Destination |
| :--- | :---: | :--- | :--- | :--- | :--- |
| `src/WheelView.cs` | 1635 | `WheelView` | WPF, DrawingContext, Dispatcher | Angle math, hit-testing, animation, drawing slices & center hub | `Core/Wheel/` (Math), `App/Views/` (Rendering & View) |
| `src/RadialWindow.cs` | 1576 | `RadialWindow` | WPF, Win32 P/Invoke, SoundService, HeroCardView | Window frame, acrylic blur, background crossfade, keyboard hotkeys, franchise subwheels | `App/Views/` (Frame), `App/Navigation/` (Keys), `App/Views/` (Transitions) |
| `src/Config.cs` | 1060 | `ItemConfig`, `GroupConfig`, `Config`, `UITheme` | FileSystem, Process, WPF Colors | Models, wheel JSON parsing, game launching, natural sorting, playtime tracking, theming | `Core/Models/`, `Infrastructure/Storage/`, `Infrastructure/Windows/`, `App/Theming/` |
| `src/Discovery/GameDiscoveryService.cs` | 808 | `GameDiscoveryService` | 10 Providers, SteamIdResolver, AppPaths | Provider orchestration, library deduplication, name filtering, cache persistence | `Discovery/`, `Discovery/Deduplication/` |
| `src/Discovery/SteamIdResolver.cs` | 637 | `SteamIdResolver`, `ResolutionResult`, `SteamSearchResult`, `OverrideEntry`, `CachedResolution` | HttpClient, JSON, AppData overrides | Steam search, community manifest parsing, local overrides management (`overrides.json`) | `Media/Identity/`, `Core/Abstractions/ISteamIdResolver.cs` |
| `src/SettingsDialog.cs` | 604 | `SettingsDialog` | WPF Controls, AppSettings, SoundService | Dialog layout, settings validation, DPAPI secret encryption, sound preview | `App/Views/SettingsDialog.cs` |
| `src/GameMediaResolver.cs` | 596 | `GameMediaResolver` | Steam, IGDB, SGDB, Wikipedia, Proxy | Coordination, fallback heuristics, identity gate, local fallback generation | `Media/MediaResolver.cs` |
| `src/IgdbMediaService.cs` | 514 | `IgdbMediaService` | HttpClient, Twitch OAuth, AppSettings | OAuth token management, IGDB GraphQL/JSON queries, candidate scoring | `Media/Sources/IgdbMediaSource.cs` |
| `src/FixMatchDialog.cs` | 481 | `FixMatchDialog`, `MatchKind`, `ManualMatch` | WPF, SteamIdResolver, SteamGridDbService | Dialog layout, candidate search, user selection, override saving | `App/Views/FixMatchDialog.cs` |
| `src/Discovery/Providers/FolderScanProvider.cs` | 477 | `FolderScanProvider` | FileSystem, Exe heuristics, VdfParser | Directory traversal, launch target resolution, game name heuristics | `Discovery/Providers/FolderScanProvider.cs` |
| `src/AppSettings.cs` | 385 | `AppSettings` | DPAPI, JSON, Secrets | Settings model, DPAPI encryption, JSON file persistence, keys.json loader | `Infrastructure/Settings/AppSettings.cs` |
| `src/SteamGridDbService.cs` | 342 | `SteamGridDbService`, `SteamGridAsset` | HttpClient, AppSettings | SGDB API queries, dimension scoring, hero/logo/icon candidate selection | `Media/Sources/SteamGridDbSource.cs` |
| `src/SoundService.cs` | 330 | `SoundService` | NAudio, Embedded resources | Resource loading, NAudio wave playback, volume management, mute states | `Infrastructure/Audio/SoundService.cs` |
| `src/SteamMediaService.cs` | 312 | `SteamMediaService`, `GameMediaInfo`, `GameMediaImageCandidate`, `SteamMediaAlternative` | HttpClient, AppData cache | Steam Store API, disk image cache, media models, title cleaning | `Media/Sources/SteamMediaSource.cs`, `Core/Models/` |
| `src/BackgroundArtworkService.cs` | 270 | `BackgroundArtworkService`, `ArtworkSelection`, `ArtworkCandidatesResult` | System.Drawing, Graphics, HTTP | Downloading images, aspect ratio validation, blur filtering, dominant color calculation | `Infrastructure/Graphics/BackgroundArtworkService.cs` |
| `src/MediaFailureCache.cs` | 254 | `MediaFailureCache`, `MediaFailureKind` | JSON, AppData | Failure tracking per provider/kind, TTL expiration, file persistence | `Media/Caching/MediaFailureCache.cs` |
| `src/Discovery/Util/NameCleaner.cs` | 220 | `NameCleaner` | Regex | Suffix stripping, Roman numeral conversion, edition removal | `Core/Naming/NameCleaner.cs` |
| `src/Discovery/Providers/RegistryProvider.cs` | 182 | `RegistryProvider` | Windows Registry | Uninstall keys traversal (HKLM/HKCU 32/64-bit) | `Discovery/Providers/RegistryProvider.cs` |
| `src/Icons.cs` | 181 | `Icons` | Win32 Shell32, WPF Imaging | Shell icon extraction, BitmapSource conversion | `Infrastructure/Windows/Icons.cs` |
| `src/HeroCardView.cs` | 179 | `HeroCardView` | Microsoft.Web.WebView2 | WebView2 hosting, JS message bridge (`window.updateHero`) | `App/Views/HeroCardView.cs` |
| `src/Discovery/Providers/BattleNetProvider.cs` | 176 | `BattleNetProvider` | FileSystem, Registry | Battle.net product.db & config parsing | `Discovery/Providers/BattleNetProvider.cs` |
| `src/ProxyMediaService.cs` | 175 | `ProxyMediaService` | HttpClient, JSON | Cloudflare Worker proxy requests | `Media/Sources/ProxyMediaSource.cs` |
| `src/Discovery/Providers/EaProvider.cs` | 167 | `EAProvider` | FileSystem, Registry | EA app / Origin local database scanning | `Discovery/Providers/EaProvider.cs` |
| `src/Discovery/Util/VdfParser.cs` | 164 | `VdfParser` | Text parsing | Valve KeyValues (VDF) tokenization & AST construction | `Core/Parsing/VdfParser.cs` |
| `src/Program.cs` | 153 | `Program` | CommandLine, WPF Application | Argument parsing, flags, service bootstrap, window startup | `App/Program.cs` (< 40 lines), `App/CompositionRoot.cs` |
| `src/WikipediaMediaService.cs` | 145 | `WikipediaMediaService` | HttpClient, MediaWiki API | Wikipedia summary fetch & candidate parsing | `Media/Sources/WikipediaMediaSource.cs` |
| `src/Discovery/Providers/XboxProvider.cs` | 143 | `XboxProvider` | WinRT / Windows Apps | Microsoft Store / Xbox app packages | `Discovery/Providers/XboxProvider.cs` |
| `src/Discovery/Providers/SteamProvider.cs` | 142 | `SteamProvider` | Registry, VdfParser | Steam library folders & ACF manifest parsing | `Discovery/Providers/SteamProvider.cs` |
| `src/Discovery/Util/NameCandidateGenerator.cs` | 137 | `NameCandidateGenerator`, `NameCandidate` | Regex, String manipulation | Candidate permutations generation | `Core/Naming/NameCandidateGenerator.cs` |
| `src/Native.cs` | 136 | `Native` | P/Invoke (User32, DwmApi, Crypt32) | Win32 declarations | `Infrastructure/Windows/Native.cs` |
| `src/Discovery/Util/NameNormalizer.cs` | 116 | `NameNormalizer` | String manipulation | Canonical alphanumeric normalization | `Core/Naming/NameNormalizer.cs` |
| `src/Voice.cs` | 98 | `Voice` | System.Speech | SpeechSynthesizer wrapper | `Infrastructure/Audio/Voice.cs` |
| `src/MediaReportService.cs` | 95 | `MediaReportService` | FileSystem, Diagnostics | Markdown table generator for library report | `Media/Reporting/MediaReportService.cs` |
| `src/ShellIntegration.cs` | 89 | `ShellIntegration` | Registry | Windows context menu registration | `Infrastructure/Windows/ShellIntegration.cs` |
| `src/JsonCompat.cs` | 71 | `JavaScriptSerializer` | System.Text.Json | JSON serialization compatibility helpers | `Infrastructure/Storage/JsonCompat.cs` |
| `src/MediaLookupDiagnostics.cs` | 67 | `MediaLookupDiagnostics`, `MediaLookupTrace` | Diagnostics | Diagnostic timing & provider hit tracing | `Media/Reporting/MediaLookupDiagnostics.cs` |
| `src/Discovery/Util/DriveHelper.cs` | 64 | `DriveHelper` | System.IO.DriveInfo | Ready drive enumeration | `Discovery/Support/DriveHelper.cs` |
| `src/Discovery/Util/TitleSanity.cs` | 63 | `TitleSanity` | Regex | Validates string plausibility as game title | `Core/Naming/TitleSanity.cs` |
| `src/Discovery/DetectedGame.cs` | 49 | `DetectedGame` | - | Domain model for discovered game | `Core/Models/DetectedGame.cs` |
| `src/Discovery/Providers/GogProvider.cs` | 47 | `GogProvider` | Registry | GOG Galaxy registry entries | `Discovery/Providers/GogProvider.cs` |
| `src/Discovery/Providers/EpicProvider.cs` | 46 | `EpicProvider` | FileSystem | Epic Games manifests (`.item`) | `Discovery/Providers/EpicProvider.cs` |
| `src/Discovery/Providers/UbisoftProvider.cs` | 44 | `UbisoftProvider` | Registry | Ubisoft Connect registry configurations | `Discovery/Providers/UbisoftProvider.cs` |
| `src/Discovery/Util/NameMatchRules.cs` | 34 | `NameMatchRules` | String manipulation | Matching predicates | `Core/Naming/NameMatchRules.cs` |
| `src/Discovery/Util/GameIdentityGate.cs` | 33 | `GameIdentityGate` | Logic | Evaluates non-game verdict | `Core/Naming/GameIdentityGate.cs` |
| `src/Discovery/Providers/ManualProvider.cs` | 31 | `ManualProvider` | FileSystem | Manual shortcuts in AppData | `Discovery/Providers/ManualProvider.cs` |
| `src/Discovery/IGameProvider.cs` | 11 | `IGameProvider` | - | Contract for game discovery providers | `Core/Abstractions/IGameProvider.cs` |
| `src/Discovery/DiscoveryUsings.cs` | 7 | - | - | Usings bundle | Superseded by single `GlobalUsings.cs` |

---

## 2. Top 10 Largest Files
1. `src/WheelView.cs` (1635 lines)
2. `src/RadialWindow.cs` (1576 lines)
3. `src/Config.cs` (1060 lines)
4. `src/Discovery/GameDiscoveryService.cs` (808 lines)
5. `src/Discovery/SteamIdResolver.cs` (637 lines)
6. `src/SettingsDialog.cs` (604 lines)
7. `src/GameMediaResolver.cs` (596 lines)
8. `src/IgdbMediaService.cs` (514 lines)
9. `src/FixMatchDialog.cs` (481 lines)
10. `src/Discovery/Providers/FolderScanProvider.cs` (477 lines)

---

## 3. God Classes & Multi-Responsibility Breakdown

### A. `WheelView` (1,635 lines)
- **Current Responsibilities**:
  1. Polar-to-Cartesian trigonometry, slice angle calculations, radius math.
  2. Hit-testing points within circular wedges/arcs.
  3. Drawing slice backgrounds, borders, gradients, icons, and center hub via WPF `DrawingContext`.
  4. Mouse motion tracking, hover state machine, spring physics animations.
- **Decomposition**:
  - `Core/Wheel/WheelGeometry.cs`: Pure calculation functions (no WPF dependencies, unit-testable).
  - `App/Views/WheelSliceRenderer.cs`: WPF drawing logic.
  - `App/Views/WheelView.cs`: Host FrameworkElement (< 300 lines).

### B. `RadialWindow` (1,576 lines)
- **Current Responsibilities**:
  1. Main window chrome and Win32 acrylic blur effect.
  2. Double-buffered background crossfade animations.
  3. Keyboard hotkeys dispatching (1-9, Esc, C, W, Arrow navigation).
  4. Integration between WheelView and WebView2 HeroCard.
  5. Pop-out subwheels and franchise navigation.
- **Decomposition**:
  - `App/Views/BackgroundTransitionManager.cs`: Image crossfade transitions.
  - `App/Navigation/RadialKeyboardHandler.cs`: Keyboard commands.
  - `App/Views/RadialWindow.cs`: Window composition (< 300 lines).

### C. `Config` (1,060 lines)
- **Current Responsibilities**:
  1. Data models (`ItemConfig`, `GroupConfig`).
  2. Loading configuration from JSON files, folder scanning, and games hub.
  3. Process launching and shortcut resolution (`.lnk` target extraction).
  4. Playtime tracking (`playtime.json`) and top games calculation.
  5. Wheel paging (`SplitPages`) and natural string sorting.
  6. Theming (`UITheme`) and accent color calculations.
- **Decomposition**:
  - `Core/Models/ItemConfig.cs`, `Core/Models/GroupConfig.cs`
  - `Infrastructure/Windows/ProcessLauncher.cs`, `ShortcutResolver.cs`
  - `Infrastructure/Storage/PlaytimeTracker.cs`, `WheelConfigLoader.cs`
  - `Core/Wheel/WheelPaginator.cs`, `NaturalSortComparer.cs`
  - `App/Theming/UITheme.cs`, `ColorHelper.cs`

---

## 4. Actual Dependency Analysis: `SteamIdResolver`

Usage across layers:
```
  [Discovery] GameDiscoveryService.cs  ---> SteamIdResolver.ResolveAsync()
  [Media]     GameMediaResolver.cs     ---> SteamIdResolver.TryGetOverride()
  [App]       FixMatchDialog.cs        ---> SteamIdResolver.SearchSteamAsync()
  [App]       RadialWindow.cs          ---> SteamIdResolver.SetOverride() / SetMediaOverride()
  [Tests]     NameCleanerTests.cs      ---> SteamIdResolver.IsUntrustedAppId()
  [Tests]     SteamResolverTests.cs    ---> SteamIdResolver.ResolveAsync()
```

### Architectural Solution:
Since `Discovery` must not depend on `Media`:
1. `ISteamIdResolver` defined in `Core/Abstractions/ISteamIdResolver.cs`.
2. `IOverrideRepository` defined in `Core/Abstractions/IOverrideRepository.cs` (handling `overrides.json`).
3. Concrete implementation located in `Media/Identity/SteamIdResolver.cs` and `OverrideRepository.cs`.
4. Discovery consumes `ISteamIdResolver` injected via constructor (with temporary static facade during migration for backward compatibility).
