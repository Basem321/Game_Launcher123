// UI + wiring contract for the IGDB-first online media service:
// no key dialog anywhere, the "Use online media service" toggle and its
// disclosure exist, attribution is visible, and no client-side key path
// remains wired to the frontend.
// Run: node --test tools/test-media-service.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const read = (relative) =>
  readFileSync(new URL(`../${relative}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const uiDir = fileURLToPath(new URL("../crates/launcher-ui/ui/", import.meta.url));
const uiFiles = [
  "index.html",
  "hero.html",
  "app.js",
  "hero_adapter.js",
  ...readdirSync(new URL("../crates/launcher-ui/ui/modules/", import.meta.url))
    .filter((name) => name.endsWith(".js"))
    .map((name) => `modules/${name}`),
];

test("no key entry dialog exists anywhere in the launcher UI", () => {
  const forbidden = [
    "optIgdbId",
    "optIgdbSecret",
    "optSgdbKey",
    "clearIgdb",
    "clearSgdb",
    "set_media_credentials",
    "test_media_connections",
    "get_media_credential_status",
    'type="password"',
    "IGDB Client ID",
    "IGDB Client Secret",
    "SteamGridDB API Key",
    "Optional Providers (API keys)",
    "New SteamGridDB API Key",
  ];
  for (const file of uiFiles) {
    const source = readFileSync(`${uiDir}${file}`, "utf8");
    for (const needle of forbidden) {
      assert.ok(!source.includes(needle), `${file} must not contain key-dialog marker: ${needle}`);
    }
  }
});

test("settings exposes the online media toggle with a one-line disclosure", () => {
  const modals = read("crates/launcher-ui/ui/modules/modals.js");
  assert.ok(modals.includes('id="optOnlineMedia"'), "toggle checkbox exists");
  assert.ok(modals.includes("Use online media service"), "toggle label exists");
  assert.ok(
    modals.includes(
      "When on, game titles are sent to the media service to fetch artwork and info. Off means keyless sources only.",
    ),
    "disclosure line exists verbatim",
  );
  assert.ok(
    modals.includes('onlineMediaEnabled: document.getElementById("optOnlineMedia").checked'),
    "toggle persists through LauncherSettings",
  );
  assert.ok(
    modals.includes('onlineMediaEnabled: document.getElementById("optOnlineMedia").checked'),
    "default-on checkbox reads prefs.onlineMediaEnabled !== false",
  );
  assert.ok(modals.includes("state.prefs.onlineMediaEnabled !== false"), "default on");
  assert.ok(modals.includes("data-reset-install-id"), "install id reset control exists");
});

test("no key-bearing Tauri commands are registered or mirrored in the JS allowlist", () => {
  const manifest = read("crates/launcher-ui/src/command_manifest.rs");
  const main = read("crates/launcher-ui/src/main.rs");
  const adapter = read("crates/launcher-ui/ui/hero_adapter.js");
  for (const removed of [
    "get_media_credential_status",
    "test_media_connections",
    "set_media_credentials",
  ]) {
    assert.ok(!manifest.includes(`"${removed}"`), `manifest must not register ${removed}`);
    assert.ok(!main.includes(`::${removed}`), `main.rs must not register ${removed}`);
    assert.ok(!adapter.includes(`"${removed}"`), `hero_adapter.js must not allow ${removed}`);
  }
  for (const added of ["get_media_service_status", "reset_media_install_id"]) {
    assert.ok(manifest.includes(`"${added}"`), `manifest registers ${added}`);
    assert.ok(main.includes(`media_online::${added}`), `main.rs registers ${added}`);
    assert.ok(adapter.includes(`"${added}"`), `hero_adapter.js allows ${added}`);
  }
});

test("settings modal shows IGDB and SteamGridDB attribution links", () => {
  const modals = read("crates/launcher-ui/ui/modules/modals.js");
  assert.ok(modals.includes("About &amp; Attribution"), "attribution section exists");
  assert.ok(
    modals.includes('href="https://www.igdb.com"') &&
      modals.includes('href="https://www.steamgriddb.com"'),
    "both attribution links exist",
  );
  assert.ok(modals.includes('rel="noopener noreferrer"'), "external links are rel-safe");
  assert.ok(modals.includes("IGDB data is provided by IGDB.com"), "IGDB attribution text");
});

test("hero card shows visible attribution wherever IGDB or SteamGridDB data appears", () => {
  const hero = read("crates/launcher-ui/ui/hero.html");
  assert.ok(hero.includes('id="heroAttribution"'), "attribution element exists");
  assert.ok(hero.includes("Metadata &amp; art from"), "IGDB attribution label");
  assert.ok(hero.includes("https://www.igdb.com"), "IGDB link");
  assert.ok(hero.includes("https://www.steamgriddb.com"), "SteamGridDB link");
  assert.ok(hero.includes("Artwork from"), "SteamGridDB attribution label");

  const heroMedia = read("crates/launcher-ui/ui/modules/hero-media.js");
  for (const field of ["igdbUrl: media.IgdbUrl", "igdbGameId: media.IgdbGameId", "imageSource: media.ImageSource", "sgdbGameId: media.SteamGridDbGameId"]) {
    assert.ok(heroMedia.includes(field), `updateHero payload carries ${field}`);
  }
});

test("low-resolution images are never stretched fullscreen as the backdrop", () => {
  const heroMedia = read("crates/launcher-ui/ui/modules/hero-media.js");
  assert.ok(heroMedia.includes("probe.naturalWidth < 1280"), "backdrop requires >=1280px width");
  assert.ok(heroMedia.includes("probe.naturalWidth / probe.naturalHeight < 1.3"), "backdrop requires wide ratio");
});

test("settings persist onlineMediaEnabled and the Worker URL is build-time configurable", () => {
  const fields = read("crates/launcher-ui/src/settings_fields.rs");
  assert.ok(fields.includes('"onlineMediaEnabled" => Ok("OnlineMediaEnabled")'));
  const settings = read("crates/launcher-ui/src/launcher_settings.rs");
  assert.ok(
    settings.includes('"OnlineMediaEnabled",') &&
      settings.includes("&mut settings.online_media_enabled"),
    "settings load OnlineMediaEnabled",
  );
  const online = read("crates/launcher-ui/src/media_online.rs");
  assert.ok(online.includes("DEFAULT_WORKER_URL"), "compile-time default URL is used");
  assert.ok(online.includes("MediaProxyUrl"), "settings override is honored");
  assert.ok(online.includes("RADIAL_MEDIA_PROXY_URL"), "runtime env override is honored");
  const build = read("build.ps1");
  assert.ok(build.includes("RADIAL_MEDIA_PROXY_URL"), "build.ps1 bakes the Worker URL");
  assert.ok(build.includes("check-committed-secrets.mjs"), "distribution builds run the secret scan");
});

test("Worker deploy files contain no secret values and no key dialog credentials", () => {
  const wrangler = read("proxy/wrangler.toml");
  assert.ok(!/TWITCH_CLIENT_SECRET\s*=/.test(wrangler), "no secret value in wrangler.toml");
  assert.ok(!/STEAMGRIDDB_API_KEY\s*=/.test(wrangler), "no SGDB secret in wrangler.toml");
  assert.ok(wrangler.includes("new_sqlite_classes"), "SQLite-backed Durable Objects migration");
  assert.ok(wrangler.includes("d1_databases"), "D1 binding configured");
  const worker = read("proxy/src/worker.js");
  assert.ok(!worker.includes("TWITCH_CLIENT_SECRET"), "worker entry does not touch secrets directly");
  const deploy = read("proxy/DEPLOY.md");
  assert.ok(!/[A-Za-z0-9]{28,}/.test(deploy.replace(/`[^`]*`/g, "")), "deploy guide has no raw key-like strings");
});
