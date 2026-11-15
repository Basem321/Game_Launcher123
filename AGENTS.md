# Agent Guide: Radial Launcher

Fortnite-style radial game launcher in .NET 8 (WPF code-only + WebView2). Designed for low-token AI comprehension.

## Essential Commands
- Build: `dotnet build -c Release` (must always have 0 errors, 0 new warnings)
- Test: `dotnet test -c Release` (140+ tests must all pass)
- Single-File Publish: `powershell -ExecutionPolicy Bypass -File .\build.ps1`

## Directory Structure
- `src/Core/`: Pure contracts (`Abstractions/`), models (`Models/`), cleaning (`Naming/`), and math (`Wheel/`). Zero WPF/Registry.
- `src/Discovery/`: Scans local launchers (`Providers/`) and resolves duplicates. Only depends on Core.
- `src/Media/`: Resolves artwork and metadata via ordered `IMediaSource` pipeline (`Sources/`), cache, and failure tracking.
- `src/Infrastructure/`: Storage (`JsonFileStore`), settings (`AppSettings`), audio (`SoundService`), and native Windows APIs.
- `src/App/`: `CompositionRoot`, `Program.cs`, WPF code-only views (`Views/`), and theming (`Theming/`).
- `assets/`: Static web resources (`web/hero.html`), sound effects (`sounds/`), and app icon (`app.ico`).
- `docs/`: Architecture guides (`ARCHITECTURE.md`), codemap (`CODEMAP.md`), refactor plan, and screenshots.
- `tests/`: Mirrors `src/` (`Core/`, `Discovery/`, `Media/`, `Infrastructure/`) + architecture reflection guard tests.

## Rules for Modifications
1. **Behavioral Invariance**: Never alter game launch behavior, asset loading paths, or user data formats.
2. **Contract Preservation**: Keep WebView2 messages (`updateHero`, `stopVideo`) and `%APPDATA%\RadialLauncher\` file schemas intact.
3. **Layer Separation**: Never add WPF/Registry references to `Core/`, and never expose WPF controls from `Media/`.
4. **Secrets Privacy**: Never log, hardcode, or commit API keys. Use untracked `Secrets.cs`.
5. **Continuous Verification**: Run `dotnet test -c Release` after every single modification before committing.
