# Codebase Map (CODEMAP)

Generated on: 2026-11-22 16:36:34

| File | Lines | Purpose | Key Public APIs |
| :--- | :---: | :--- | :--- |
| `src/App/CompositionRoot.cs` | 235 | CompositionRoot | `CompositionRoot` |
| `src/App/Config.cs` | 961 | Config | `Config, UITheme` |
| `src/App/Program.cs` | 15 | Application entry point delegating execution to CompositionRoot. | `Program` |
| `src/App/Theming/ColorHelper.cs` | 113 | Calculates and adjusts accent colors, HSV lifts, and artwork average colors. | `ColorHelper` |
| `src/App/Theming/UITheme.cs` | 83 | Theme settings defining wheel visual metrics, fonts, accents, and sound toggles. | `UITheme` |
| `src/App/Views/BackgroundTransitionManager.cs` | 137 | BackgroundTransitionManager | `BackgroundTransitionManager` |
| `src/App/Views/FixMatchDialog.cs` | 480 | Manual match dialog: searches Steam, IGDB and SteamGridDB and lets the user | `FixMatchDialog, MatchKind, ManualMatch` |
| `src/App/Views/HeroCardView.cs` | 248 | HeroCardView | `HeroCardView` |
| `src/App/Views/MascotSpikeOverlay.cs` | 308 | MascotSpikeOverlay | `-` |
| `src/App/Views/MascotSpinWheelAdapter.cs` | 43 | Starts the existing wheel animator and reports its stop to the Core sequence. | `-` |
| `src/App/Views/MascotStageProbe.cs` | 70 | Hidden integration probe for the WebView2 bridge and repeated scene lifecycle. | `-` |
| `src/App/Views/RadialKeyboardHandler.cs` | 162 | Encapsulates keyboard navigation, shortcut keys, and cycling for RadialWindow. | `RadialKeyboardHandler` |
| `src/App/Views/RadialWindow.cs` | 2510 | RadialWindow | `RadialWindow` |
| `src/App/Views/SettingsDialog.cs` | 692 | SettingsDialog | `SettingsDialog` |
| `src/App/Views/WebViewMascotStage.cs` | 170 | WebViewMascotStage | `-` |
| `src/App/Views/WheelView.cs` | 1705 | WheelView | `WheelView` |
| `src/App/WebViewEnvironmentProvider.cs` | 69 | WebViewEnvironmentProvider | `-` |
| `src/Core/Abstractions/IAppPaths.cs` | 12 | Standard file and directory paths used by the application. | `IAppPaths` |
| `src/Core/Abstractions/IClock.cs` | 10 | Abstracts system clock for deterministic testing of cache TTL and timings. | `IClock` |
| `src/Core/Abstractions/IFailureCache.cs` | 11 | Tracks provider failure history to avoid hammering unreachable or unhelpful endpoints. | `IFailureCache` |
| `src/Core/Abstractions/IGameProvider.cs` | 11 | IGameProvider | `IGameProvider` |
| `src/Core/Abstractions/IMascotStage.cs` | 20 | Performs one mascot choreography step without depending on a UI framework. | `IMascotStage` |
| `src/Core/Abstractions/IMediaCache.cs` | 12 | Cache for resolved game media info. | `IMediaCache` |
| `src/Core/Abstractions/IMediaSource.cs` | 16 | Represents a source capable of resolving game media (artwork, logos, videos, metadata). | `IMediaSource` |
| `src/Core/Abstractions/IOverrideRepository.cs` | 12 | Stores and retrieves user manual match overrides. | `IOverrideRepository` |
| `src/Core/Abstractions/ISecretStore.cs` | 10 | Stores and retrieves encrypted application secrets (API keys, tokens). | `ISecretStore` |
| `src/Core/Abstractions/ISoundPlayer.cs` | 9 | Plays user feedback audio cues and UI sound effects. | `ISoundPlayer` |
| `src/Core/Abstractions/ISpinWheel.cs` | 12 | Small boundary between mascot choreography and the existing wheel spin. | `ISpinWheel` |
| `src/Core/Abstractions/ISteamIdResolver.cs` | 12 | Resolves a game title to a verified Steam AppID. | `ISteamIdResolver` |
| `src/Core/Mascot/CharacterDefinition.cs` | 153 | Validated, UI-independent representation of assets/web/mascot/character.json. | `CharacterDefinition, CharacterTiming, CharacterTuning, CharacterReferencePosition, CharacterDefinitionException` |
| `src/Core/Mascot/NullMascotStage.cs` | 31 | No-op choreography that starts the wheel at the push impact point. | `NullMascotStage` |
| `src/Core/Mascot/SpinSequence.cs` | 199 | Runs mascot steps around an existing spin and reveals as soon as it stops. | `SpinSequenceState, SpinSequence` |
| `src/Core/Models/CachedResolution.cs` | 15 | Persisted entry in the Steam resolution cache. | `CachedResolution` |
| `src/Core/Models/DetectedGame.cs` | 48 | DetectedGame | `DetectedGame` |
| `src/Core/Models/GroupConfig.cs` | 15 | GroupConfig | `GroupConfig` |
| `src/Core/Models/ItemConfig.cs` | 24 | ItemConfig | `ItemConfig` |
| `src/Core/Models/MediaFailureKind.cs` | 11 | Classifies media lookup failure kinds and their retention TTLs. | `MediaFailureKind` |
| `src/Core/Models/MediaQuery.cs` | 18 | Query parameters for resolving game media. | `MediaQuery` |
| `src/Core/Models/MediaResult.cs` | 61 | Candidate image URL and resolution metadata. | `GameMediaImageCandidate, SteamMediaAlternative, MediaResult, GameMediaInfo` |
| `src/Core/Models/OverrideEntry.cs` | 10 | Manual user match override for a game entry. | `OverrideEntry` |
| `src/Core/Models/ResolutionResult.cs` | 10 | Result of resolving a game name to a Steam AppID. | `ResolutionResult` |
| `src/Core/Models/SteamSearchResult.cs` | 8 | Search hit returned by Steam Store API. | `SteamSearchResult` |
| `src/Core/Naming/GameIdentityGate.cs` | 33 | GameIdentityGate | `GameIdentityGate` |
| `src/Core/Naming/NameCandidateGenerator.cs` | 137 | Creates a bounded, ordered set of safe search names from an installed title. | `NameCandidate, NameCandidateGenerator` |
| `src/Core/Naming/NameCleaner.cs` | 220 | NameCleaner | `NameCleaner` |
| `src/Core/Naming/NameMatchRules.cs` | 34 | NameMatchRules | `NameMatchRules` |
| `src/Core/Naming/NameNormalizer.cs` | 116 | NameNormalizer | `NameNormalizer` |
| `src/Core/Naming/TitleSanity.cs` | 63 | TitleSanity | `TitleSanity` |
| `src/Core/Parsing/VdfParser.cs` | 164 | VdfParser | `VdfParser` |
| `src/Core/Theming/AccentColorExtractor.cs` | 135 | AccentColorExtractor | `AccentColorExtractor` |
| `src/Core/Theming/PlaytimeFormatter.cs` | 59 | PlaytimeFormatter | `PlaytimeFormatter` |
| `src/Core/Wheel/AutoCollectionBuilder.cs` | 148 | AutoCollectionBuilder | `GameCollection, AutoCollectionBuilder` |
| `src/Core/Wheel/GameSorter.cs` | 27 | GameSorter | `GameSorter` |
| `src/Core/Wheel/SpinPlanner.cs` | 82 | SpinPlanner | `SpinStep, SpinPlan, SpinPlanner` |
| `src/Core/Wheel/WheelGeometry.cs` | 86 | Pure mathematical functions for radial wheel layout, trigonometry, and hit-testing. | `WheelGeometry` |
| `src/Core/Wheel/WheelPaginator.cs` | 30 | Calculates wheel page distribution and slice batching. | `WheelPaginator` |
| `src/Discovery/GameDiscoveryService.cs` | 807 | GameDiscoveryService | `GameDiscoveryService` |
| `src/Discovery/Providers/BattleNetProvider.cs` | 175 | BattleNetProvider | `BattleNetProvider` |
| `src/Discovery/Providers/EaProvider.cs` | 166 | EaProvider | `EAProvider` |
| `src/Discovery/Providers/EpicProvider.cs` | 46 | EpicProvider | `EpicProvider` |
| `src/Discovery/Providers/FolderScanProvider.cs` | 476 | FolderScanProvider | `FolderScanProvider` |
| `src/Discovery/Providers/GogProvider.cs` | 47 | GogProvider | `GogProvider` |
| `src/Discovery/Providers/ManualProvider.cs` | 31 | ManualProvider | `ManualProvider` |
| `src/Discovery/Providers/RegistryProvider.cs` | 181 | RegistryProvider | `RegistryProvider` |
| `src/Discovery/Providers/SteamProvider.cs` | 141 | SteamProvider | `SteamProvider` |
| `src/Discovery/Providers/UbisoftProvider.cs` | 43 | UbisoftProvider | `UbisoftProvider` |
| `src/Discovery/Providers/XboxProvider.cs` | 142 | XboxProvider | `XboxProvider` |
| `src/Discovery/Support/DriveHelper.cs` | 64 | DriveHelper | `DriveHelper` |
| `src/GlobalUsings.cs` | 19 | GlobalUsings | `-` |
| `src/Infrastructure/Audio/SoundService.cs` | 437 | SoundService | `SoundService` |
| `src/Infrastructure/Audio/Voice.cs` | 98 | Voice | `Voice` |
| `src/Infrastructure/Graphics/BackgroundArtworkService.cs` | 269 | BackgroundArtworkService | `ArtworkSelection, ArtworkCandidatesResult, BackgroundArtworkService` |
| `src/Infrastructure/Graphics/LocalFallbackSource.cs` | 37 | Generates 1920x1080 procedural gradient background artwork from the installed game icon and title. | `LocalFallbackSource` |
| `src/Infrastructure/Settings/AppSettings.cs` | 398 | AppSettings | `AppSettings` |
| `src/Infrastructure/Settings/Secrets.cs` | 8 | Secrets | `Secrets` |
| `src/Infrastructure/Settings/Secrets.example.cs` | 8 | Secrets.example | `Secrets` |
| `src/Infrastructure/Storage/AccentColorStore.cs` | 127 | AccentColorStore | `AccentCacheEntry, AccentColorStore` |
| `src/Infrastructure/Storage/AppPaths.cs` | 23 | Provides standard directory and file paths used by Radial Launcher. | `AppPaths` |
| `src/Infrastructure/Storage/JsonCompat.cs` | 71 | JsonCompat | `JavaScriptSerializer` |
| `src/Infrastructure/Storage/LaunchHistoryStore.cs` | 182 | LaunchHistoryStore | `LaunchHistoryEntry, LaunchHistoryStore` |
| `src/Infrastructure/Storage/OverrideRepository.cs` | 152 | OverrideRepository | `OverrideRepository` |
| `src/Infrastructure/Storage/PinnedStore.cs` | 151 | PinnedStore | `PinnedStore` |
| `src/Infrastructure/Storage/PlaytimeTracker.cs` | 156 | Tracks game playtimes, launch history for Gaming Wrapped, and calculates top played titles. | `PlaytimeTracker` |
| `src/Infrastructure/Storage/SystemClock.cs` | 14 | Standard system clock returning DateTime.UtcNow. | `SystemClock` |
| `src/Infrastructure/Storage/WheelConfigLoader.cs` | 527 | Loads radial wheel configurations from JSON, directories, or auto-discovered game libraries. | `WheelConfigLoader` |
| `src/Infrastructure/Windows/GameProcessMonitor.cs` | 170 | GameProcessMonitor | `GameProcessMonitor` |
| `src/Infrastructure/Windows/Icons.cs` | 181 | Icons | `Icons` |
| `src/Infrastructure/Windows/Native.cs` | 150 | Native | `-` |
| `src/Infrastructure/Windows/ProcessLauncher.cs` | 106 | Starts processes, games, and URL protocol handlers from ItemConfig items. | `ProcessLauncher` |
| `src/Infrastructure/Windows/ShellIntegration.cs` | 89 | ShellIntegration | `-` |
| `src/Infrastructure/Windows/ShortcutResolver.cs` | 30 | Resolves Windows shortcut (.lnk) files to their real target paths via Windows Script Host. | `ShortcutResolver` |
| `src/Infrastructure/Windows/SystemPowerState.cs` | 43 | SystemPowerState | `-` |
| `src/Media/Caching/MediaFailureCache.cs` | 245 | MediaFailureCache | `MediaFailureCache` |
| `src/Media/Identity/SteamIdResolutionService.cs` | 22 | Service resolving game identity to Steam AppIDs, implementing ISteamIdResolver. | `SteamIdResolutionService` |
| `src/Media/Identity/SteamIdResolver.cs` | 520 | Steam's placeholder "Spacewar" AppID. It ships with the client as a sandbox entry, | `SteamIdResolver` |
| `src/Media/MediaResolver.cs` | 443 | Coordinates game media resolution across ordered IMediaSource providers. | `MediaResolver` |
| `src/Media/Reporting/MediaLookupDiagnostics.cs` | 66 | MediaLookupDiagnostics | `MediaLookupTrace, MediaLookupDiagnostics` |
| `src/Media/Reporting/MediaReportService.cs` | 94 | MediaReportService | `MediaReportService` |
| `src/Media/Sources/IgdbMediaService.cs` | 513 | IgdbMediaService | `IgdbMediaService` |
| `src/Media/Sources/IgdbMediaSource.cs` | 24 | Media source resolving cover, metadata, and trailers from IGDB. | `IgdbMediaSource` |
| `src/Media/Sources/ProxyMediaService.cs` | 174 | ProxyMediaService | `ProxyMediaService` |
| `src/Media/Sources/ProxyMediaSource.cs` | 19 | Media source delegating to hosted proxy endpoint. | `ProxyMediaSource` |
| `src/Media/Sources/SteamGridDbService.cs` | 341 | SteamGridDbService | `SteamGridDbService, SteamGridAsset` |
| `src/Media/Sources/SteamGridDbSource.cs` | 24 | Media source resolving artwork, banners, and transparent logos from SteamGridDB. | `SteamGridDbSource` |
| `src/Media/Sources/SteamMediaService.cs` | 273 | SteamMediaService | `SteamMediaService` |
| `src/Media/Sources/SteamMediaSource.cs` | 252 | Media source resolving official store data, artwork, and trailers from Steam Store API. | `SteamMediaSource` |
| `src/Media/Sources/WikipediaMediaService.cs` | 144 | WikipediaMediaService | `WikipediaMediaService` |
| `src/Media/Sources/WikipediaMediaSource.cs` | 19 | Media source resolving game synopsis and box cover from Wikipedia. | `WikipediaMediaSource` |
