// Guard panel toggle contract (owner approval 2026-12-14): the app
// itself can start/stop the Guard — Start Guard button beside Stop
// Guard in the overview, Start shown only while idle and Stop only
// while active, both behind the interactive (guard_controls) panel.
// The backend gates guard_start on the flag and never gates guard_stop.
// Run: node --test tools/test-guard-panel.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const readUi = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/ui/${relative}`, import.meta.url), "utf8");
const readSrc = (relative) =>
  readFileSync(new URL(`../crates/launcher-ui/src/${relative}`, import.meta.url), "utf8");

const html = readUi("index.html");
const panel = readUi("modules/guard-panel.js");
const commands = readSrc("guard_commands.rs").replace(/\r\n/g, "\n");

test("panel HTML exposes Start beside Stop", () => {
  assert.ok(html.includes('id="guardStartBtn"'), "Start Guard button must exist");
  assert.ok(html.includes('id="guardStopBtn"'), "Stop Guard button must exist");
  const advancedAt = html.indexOf('id="advancedOverlay"');
  assert.ok(advancedAt > 0 && advancedAt < html.indexOf('id="guardStartBtn"')
    && advancedAt < html.indexOf('id="guardStopBtn"'),
    "Guard controls live inside the collapsed-by-default Advanced sheet");
});

test("Start/Stop buttons invoke guard_start/guard_stop and refresh status", () => {
  assert.ok(panel.includes('toggleGuard("guard_start"'), "panel must call guard_start");
  assert.ok(panel.includes('toggleGuard("guard_stop"'), "panel must call guard_stop");
  assert.ok(panel.includes("await refreshGuardPanel()"), "both actions refresh the Guard status");
  assert.ok(panel.includes("Guard ${label} failed"), "failed toggles surface in panelSummary");
  assert.ok(panel.includes("manual-panel.exe"), "synthetic fallback hint must exist");
  assert.ok(panel.includes("guardStartHint"), "hint derivation must exist");
  const app = readFileSync(new URL("../crates/launcher-ui/ui/app.js", import.meta.url), "utf8");
  assert.ok(!app.includes('getElementById("guardStopBtn")'), "Stop Guard has one owner (guard-panel)");
  assert.ok(!app.includes('getElementById("guardStartBtn")'), "Start Guard has one owner (guard-panel)");
  assert.ok(panel.includes('getElementById("guardStartBtn")?.addEventListener("click"'),
    "guard-panel owns the Start button");
  assert.ok(panel.includes('getElementById("guardStopBtn")?.addEventListener("click"'),
    "guard-panel owns the Stop button");
  const mainSwitch = readFileSync(new URL("../crates/launcher-ui/ui/modules/lower-ping.js", import.meta.url), "utf8");
  for (const forbidden of ["guard_start", "guard_stop", "guard_restore_offender", "guard_protect_app",
    "set_guard_profile", "guard_dry_run", "guard_metrics"]) {
    assert.ok(!mainSwitch.includes(forbidden), `main switch must never invoke ${forbidden}`);
  }
  const modals = readFileSync(new URL("../crates/launcher-ui/ui/modules/modals.js", import.meta.url), "utf8");
  assert.ok(!modals.includes('id="optGuard"'), "Settings no longer exposes the Guard technical toggle");
  assert.ok(modals.includes("gameGuardEnabled: !!state.prefs.gameGuardEnabled"),
    "Settings preserves the Guard flag without optGuard");
});

test("buttons toggle by active state in interactive overview", () => {
  assert.ok(panel.includes("startBtn.hidden = active"), "Start hidden while active");
  assert.ok(panel.includes("stopBtn.hidden = !active"), "Stop hidden while idle");
});

test("Start/Stop respect hidden despite sec-btn inline-flex display", () => {
  const css = readUi("styles.css");
  assert.ok(css.includes(".sec-btn[hidden]"), "hidden sec-btns must actually hide");
});

test("section tabs play a single click and never the scan loop", () => {
  assert.ok(!panel.includes("guard_scan"), "Guard must not play the looping scan sound");
  assert.ok(!panel.includes("startNamedLoop"), "Guard must not start named audio loops");
  assert.ok(!panel.includes("stopNamedLoop"), "Guard must not manage named audio loops");
  assert.ok(panel.includes('sfx("button_click")'), "Guard section switches use the click sound");
  assert.ok(!panel.includes("panel_expand") && !panel.includes("panel_collapse"),
    "Guard nav uses the click sound instead of panel transitions");
  const openTabBody = panel.slice(panel.indexOf("export async function openTab"), panel.indexOf("let guardPanelSeq"));
  assert.ok(openTabBody.includes('sfx("button_click")'), "Guard nav openTab plays the click sound");
  assert.ok(openTabBody.includes('.guard-subtab') || panel.includes(".guard-subtab"),
    "Guard nav hover coverage includes guard subtabs");
});

test("Guard nav pills and top tabs route through the click sound", () => {
  const app = readFileSync(new URL("../crates/launcher-ui/ui/app.js", import.meta.url), "utf8");
  assert.ok(app.includes('getElementById("guardPill").addEventListener("click", () => openTab("guard"))'),
    "Guard pill opens Guard via openTab (which plays button_click)");
  assert.ok(panel.includes('.nav-tab, .guard-subtab, .guard-pill'),
    "delegated hover covers Guard nav pills");
});

test("backend gates start on guard_controls but never stop", () => {
  const start = commands.slice(commands.indexOf("pub async fn guard_start"));
  const startBody = start.slice(0, start.indexOf("\n}\n") + 3);
  assert.ok(
    startBody.includes("ensure_guard_controls"),
    "guard_start must require guard_controls",
  );
  const stop = commands.slice(commands.indexOf("pub async fn guard_stop"));
  const stopBody = stop.slice(0, stop.indexOf("\n}\n") + 3);
  assert.ok(
    !stopBody.includes("ensure_guard_controls"),
    "guard_stop must stay ungated (rollback-safe)",
  );
});
