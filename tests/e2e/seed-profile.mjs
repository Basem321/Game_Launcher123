// Neutral fixture seeder for isolated WebdriverIO E2E runs.
// Writes ONLY inside the disposable profile directory (%TEMP%\radial-launcher-e2e-profile).
// Never touches %APPDATA%\RadialLauncher or Documents\Game Groups.
import fs from 'node:fs';
import path from 'node:path';

export function profileDataDir(appDataBase) {
  return path.join(appDataBase, 'RadialLauncher');
}

export function resetProfileDir(appDataBase) {
  const dir = profileDataDir(appDataBase);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

export function seedExpandedProfile(appDataBase, mockBaseUrl) {
  const dir = resetProfileDir(appDataBase);
  const artworkDir = path.join(dir, 'artwork');
  fs.mkdirSync(artworkDir, { recursive: true });

  const labels = [
    'Alpha', 'Bravo', 'Charlie', 'Delta', 'Echo', 'Foxtrot', 'Golf', 'Hotel',
    'India', 'Juliet', 'Kilo', 'Lima', 'Mike', 'November', 'Oscar', 'Papa',
  ];

  // Neutral fixture games with non-existent placeholder targets so nothing real can ever launch.
  const games = labels.map((label, idx) => ({
    Name: `Fixture ${label}`,
    Source: 'Manual',
    LaunchTarget: idx < 6 ? `C:\\RadialE2EFixture\\fixture_${label.toLowerCase()}.exe` : '',
    LaunchArgs: '',
    InstallDir: '',
    ExePath: idx < 6 ? `C:\\RadialE2EFixture\\fixture_${label.toLowerCase()}.exe` : '',
    SteamAppId: '',
    UniqueId: `Manual_Fixture${label}`,
    Genre: idx % 2 === 0 ? 'Puzzle' : 'Strategy',
    ...(label === 'Charlie'
      ? {
          ReleaseDate: '2023-06-15',
          Franchise: [
            {
              Name: 'Fixture Charlie Side Story',
              Date: '2024-09-01',
              LaunchTarget: 'C:\\RadialE2EFixture\\charlie_side.exe',
            },
          ],
        }
      : {}),
  }));

  // Add mock-scenario titles to exercise mock proxy responses.
  games.push(
    {
      Name: 'mock:ok',
      Source: 'Manual',
      LaunchTarget: '',
      LaunchArgs: '',
      InstallDir: '',
      ExePath: '',
      SteamAppId: '',
      UniqueId: 'Manual_MockOk',
    },
    {
      Name: 'mock:delayed',
      Source: 'Manual',
      LaunchTarget: '',
      LaunchArgs: '',
      InstallDir: '',
      ExePath: '',
      SteamAppId: '',
      UniqueId: 'Manual_MockDelayed',
    },
    {
      Name: 'mock:corrupt_image',
      Source: 'Manual',
      LaunchTarget: '',
      LaunchArgs: '',
      InstallDir: '',
      ExePath: '',
      SteamAppId: '',
      UniqueId: 'Manual_MockCorrupt',
    },
    {
      Name: 'mock:server_error',
      Source: 'Manual',
      LaunchTarget: '',
      LaunchArgs: '',
      InstallDir: '',
      ExePath: '',
      SteamAppId: '',
      UniqueId: 'Manual_MockServerError',
    },
  );

  fs.writeFileSync(path.join(dir, 'games.json'), JSON.stringify(games, null, 2));
  fs.writeFileSync(
    path.join(dir, 'library.json'),
    JSON.stringify({ schema: 2, generatedAt: '2026-12-16T00:00:00Z', games }, null, 2),
  );

  // Deterministic startup wheel via the shipped RADIAL_LAUNCHER_STARTUP_TARGET
  // feature. This keeps host-discovered games out of the wheel/cards while
  // preserving fixture Franchise/ReleaseDate metadata for Timeline tests.
  const startupWheel = {
    group: 'E2E Fixtures',
    center: 'gamble',
    items: games.map((game) => ({
      label: game.Name,
      path: game.ExePath || `C:\\RadialE2EFixture\\${game.UniqueId}.exe`,
      uniqueId: game.UniqueId,
      source: 'Manual',
      genre: game.Genre || '',
      ...(game.ReleaseDate ? { date: game.ReleaseDate } : {}),
      ...(game.Franchise
        ? {
            franchise: game.Franchise.map((child) => ({
              label: child.Name,
              path: child.LaunchTarget,
              date: child.Date,
            })),
          }
        : {}),
    })),
  };
  fs.writeFileSync(path.join(dir, 'startup-wheel.json'), JSON.stringify(startupWheel, null, 2));
  fs.writeFileSync(path.join(dir, 'pins.json'), JSON.stringify(['Manual_FixtureCharlie'], null, 2));
  fs.writeFileSync(
    path.join(dir, 'settings.json'),
    JSON.stringify({
      SoundsEnabled: true,
      Muted: false,
      SoundVolume: 0.7,
      StartupSoundEnabled: true,
      SpinEnabled: true,
      AccentColors: true,
      SlideArtwork: true,
      GameGuardEnabled: false,
      MediaProxyUrl: mockBaseUrl,
    }, null, 2),
  );

  const nowIso = new Date().toISOString();
  fs.writeFileSync(
    path.join(dir, 'launch_history.json'),
    JSON.stringify({
      Manual_FixtureAlpha: { uniqueId: 'Manual_FixtureAlpha', lastLaunchedUtc: nowIso, launchCount: 3, minutes: 95 },
      Manual_FixtureBravo: { uniqueId: 'Manual_FixtureBravo', lastLaunchedUtc: nowIso, launchCount: 1, minutes: 45 },
    }, null, 2),
  );

  // Pre-seed deterministic media cache entries covering image, wide backdrop, video, empty video, invalid URL, and network error.
  const mediaCache = {
    Manual_FixtureCharlie: {
      Title: 'Fixture Charlie',
      Source: 'MockProxy',
      Genre: 'Puzzle',
      Description: 'Pinned fixture with wide backdrop and valid cover.',
      HeroUrl: `${mockBaseUrl}/img/wide.png`,
      PosterUrl: `${mockBaseUrl}/img/ok.png`,
      CoverUrl: `${mockBaseUrl}/img/ok.png`,
      VideoUrl: '',
      VideoType: '',
      VideoIds: [],
      ImageSource: 'MockProxy',
      VideoSource: 'none',
      CachedAt: nowIso,
      LookupVersion: 6,
    },
    Manual_FixtureAlpha: {
      Title: 'Fixture Alpha',
      Source: 'MockProxy',
      Genre: 'Puzzle',
      Description: 'Fixture with broken video URL to exercise error fallback.',
      HeroUrl: `${mockBaseUrl}/img/wide.png`,
      PosterUrl: `${mockBaseUrl}/img/ok.png`,
      CoverUrl: `${mockBaseUrl}/img/ok.png`,
      VideoUrl: `${mockBaseUrl}/video/broken.mp4`,
      VideoType: 'mp4',
      VideoIds: [],
      ImageSource: 'MockProxy',
      VideoSource: 'MockProxy',
      CachedAt: nowIso,
      LookupVersion: 6,
    },
    Manual_FixtureBravo: {
      Title: 'Fixture Bravo',
      Source: 'MockProxy',
      Genre: 'Strategy',
      Description: 'Fixture with unsafe non-HTTP video URL (must be suppressed).',
      HeroUrl: `${mockBaseUrl}/img/wide.png`,
      PosterUrl: `${mockBaseUrl}/img/ok.png`,
      CoverUrl: `${mockBaseUrl}/img/ok.png`,
      VideoUrl: 'file:///C:/invalid/trailer.mp4',
      VideoType: 'mp4',
      VideoIds: [],
      ImageSource: 'MockProxy',
      VideoSource: 'MockProxy',
      CachedAt: nowIso,
      LookupVersion: 6,
    },
    Manual_FixtureDelta: {
      Title: 'Fixture Delta',
      Source: 'MockProxy',
      Genre: 'Action',
      Description: 'Fixture with no media (tests fallback placeholder).',
      HeroUrl: '',
      PosterUrl: '',
      CoverUrl: '',
      VideoUrl: '',
      VideoType: '',
      VideoIds: [],
      ImageSource: '',
      VideoSource: 'none',
      CachedAt: nowIso,
      LookupVersion: 6,
    },
  };
  fs.writeFileSync(path.join(dir, 'media_cache.json'), JSON.stringify(mediaCache, null, 2));
  return dir;
}
