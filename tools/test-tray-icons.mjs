// Tray UI contract:
// - launcher-ui owns the single visible tray icon (embedded app icon,
//   resource group 32512) and the single global hotkey;
// - guard-agent is a headless session helper with no tray icon or hotkey,
//   so there is only one running app/tray presence;
// - blocking pipe I/O is offloaded from the tray message loop.
// Run: node --test tools/test-tray-icons.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const repoPath = (relative) => fileURLToPath(new URL(`../${relative}`, import.meta.url));
const readRepo = (relative) => readFileSync(repoPath(relative), "utf8");

function readRustTree(relative) {
  const root = repoPath(relative);
  const files = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry);
      if (statSync(full).isDirectory()) walk(full);
      else if (entry.endsWith(".rs")) files.push(full);
    }
  };
  walk(root);
  return files.map((file) => readFileSync(file, "utf8")).join("\n");
}

test("guard-agent embeds the shared application icon", () => {
  const cargo = readRepo("crates/guard-agent/Cargo.toml");
  const build = readRepo("crates/guard-agent/build.rs");
  assert.ok(cargo.includes("tauri-winres"), "guard-agent must compile Windows resources");
  assert.ok(build.includes("launcher-ui/icons/icon.ico"), "build.rs embeds the shared icon.ico");
  assert.ok(build.includes("set_icon("), "build.rs registers the icon resource");
});

test("guard-agent owns no tray icon or global hotkey (single app presence)", () => {
  const source = readRustTree("crates/guard-agent/src");
  for (const forbidden of [
    "Shell_NotifyIconW",
    "NOTIFYICONDATAW",
    "NIM_ADD",
    "RegisterHotKey",
    "TrackPopupMenu",
  ]) {
    assert.ok(!source.includes(forbidden), `guard-agent must not own the tray/hotkey: found ${forbidden}`);
  }
  assert.ok(!existsSync(repoPath("crates/guard-agent/src/tray.rs")), "agent tray module must be removed");
  assert.ok(!existsSync(repoPath("crates/guard-agent/src/tray")), "agent tray directory must be removed");
  const main = readRepo("crates/guard-agent/src/main.rs");
  assert.ok(!main.includes("mod tray"), "agent main must not mount a tray module");
  assert.ok(main.includes("park_timeout"), "agent main blocks headlessly until shutdown");
});

test("launcher-ui is the sole tray owner and loads the embedded app icon", () => {
  const tray = readRepo("crates/launcher-ui/src/tray_hotkey.rs");
  const icon = readRepo("crates/launcher-ui/src/tray_icon.rs");
  assert.ok(tray.includes("Shell_NotifyIconW(NIM_ADD"), "launcher-ui adds the sole tray icon");
  assert.ok(tray.includes("RegisterHotKey"), "launcher-ui owns the sole global hotkey");
  assert.ok(tray.includes("hIcon: app_icon()"), "tray uses the app_icon helper");
  assert.ok(icon.includes("APP_ICON_RESOURCE_ID: usize = 32512"), "resource id 32512 is used");
  assert.ok(icon.includes("LoadImageW("), "icon is loaded from the executable resource");
  assert.ok(
    !tray.includes("hIcon: LoadIconW(None, IDI_APPLICATION)"),
    "tray must not default to the stock generic application icon",
  );
});

test("tray message loop offloads blocking Guard/exit IPC", () => {
  const tray = readRepo("crates/launcher-ui/src/tray_hotkey.rs");
  assert.ok(tray.includes("spawn_guard_request(Request::Off)"), "Stop Guard is offloaded");
  assert.ok(tray.includes("spawn_exit_with_clean_guard()"), "Exit cleanup is offloaded");
  const wndProc = tray.slice(
    tray.indexOf('unsafe extern "system" fn wnd_proc'),
    tray.indexOf("unsafe fn show_context_menu"),
  );
  assert.ok(wndProc.length > 0, "wnd_proc must exist");
  assert.ok(!wndProc.includes("send_to_agent("), "WndProc must not block on pipe I/O");
  assert.ok(tray.includes("PostThreadMessageW("), "cleanup posts WM_QUIT back to the tray thread");
});
