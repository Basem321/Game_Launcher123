// Installer / build contract regression tests for friend Setup.exe failures:
// canonical Program Files path, rollback after moveStarted, no blanket shortcut
// deletion on failure, explicit [UninstallDelete] of the 4 exes, AV guidance,
// and build-stamped AppVersion + staged SHA-256 verification.
// Run: node --test tools/test-installer-setup-contract.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

test("Inno script keeps canonical path, explicit UninstallDelete, AV guidance, no blanket shortcut wipe", () => {
  const iss = read("installer/RadialSetup.iss");
  assert.match(iss, /DefaultDirName=\{autopf\}\\RadialGuard/);
  assert.match(iss, /ArchitecturesInstallIn64BitMode=x64compatible/);
  assert.match(iss, /AppVerName=\{#AppVerName\}/);
  assert.match(iss, /VersionInfoVersion=\{#VersionInfoVersion\}/);
  assert.match(iss, /UninstallDisplayName=Radial Launcher \{#AppVersion\}/);
  assert.match(iss, /\[UninstallDelete\]/);
  for (const exe of ["launcher-ui.exe", "guard-service.exe", "guard-agent.exe", "guard-cli.exe"]) {
    assert.ok(iss.includes(`Type: files; Name: "{app}\\${exe}"`), `missing UninstallDelete for ${exe}`);
  }
  assert.ok(!iss.includes("RemoveCreatedShortcuts"), "old RemoveCreatedShortcuts must not be used");
  assert.match(iss, /Protection history/);
  assert.match(iss, /Exclusions/);
  assert.match(iss, /setup-diagnostic\.log/);
});

test("install.ps1 and build.ps1 enforce rollback, canonical assertion, and build stamp", () => {
  const ps = read("installer/install.ps1");
  assert.match(ps, /backedUpNames/);
  assert.match(ps, /rollback of|Binary rollback|rolling back binaries/i);
  assert.match(ps, /ProfileImagePath/);
  assert.match(ps, /SimulatePostMoveFailure is permitted only together with -TestMode/);
  assert.match(ps, /launcher-ui\.exe is missing after binary move/);
  assert.match(ps, /WorkingDirectory/);
  assert.match(ps, /IconLocation/);

  const bp = read("build.ps1");
  assert.match(bp, /radial-media\.kmr402050\.workers\.dev/);
  assert.match(bp, /RADIAL_BUILD_STAMP/);
  assert.match(bp, /Get-FileHash .*SHA256/);
  assert.match(bp, /RADIAL_DISTRIBUTION/);
});

test("PowerShell temp-dir dry-run tests for install.ps1 rollback and shortcuts", { skip: process.platform !== "win32" }, () => {
  const script = path.join(root, "tools", "test-installer-dryrun.ps1");
  const proc = spawnSync(
    "powershell.exe",
    ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", script],
    { encoding: "utf8", timeout: 120000, windowsHide: true }
  );
  assert.equal(proc.error, undefined, String(proc.error));
  assert.equal(proc.status, 0, `stdout:\n${proc.stdout}\nstderr:\n${proc.stderr}`);
});
