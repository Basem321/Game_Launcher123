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
});

test("Start button invokes guard_start with a basename hint", () => {
  assert.ok(panel.includes('invoke("guard_start"'), "panel must call guard_start");
  assert.ok(panel.includes("manual-panel.exe"), "synthetic fallback hint must exist");
  assert.ok(panel.includes("guardStartHint"), "hint derivation must exist");
});

test("buttons toggle by active state in interactive overview", () => {
  assert.ok(panel.includes("startBtn.hidden = active"), "Start hidden while active");
  assert.ok(panel.includes("stopBtn.hidden = !active"), "Stop hidden while idle");
});

test("Start/Stop respect hidden despite sec-btn inline-flex display", () => {
  const css = readUi("styles.css");
  assert.ok(css.includes(".sec-btn[hidden]"), "hidden sec-btns must actually hide");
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
