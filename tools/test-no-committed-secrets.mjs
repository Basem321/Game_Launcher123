// Release guard: no key-like provider secret may be committed anywhere.
// Run: node --test tools/test-no-committed-secrets.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { scanRepo, scanText } from "./secret-scan.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

test("repository contains no committed key-like secrets", () => {
  const findings = scanRepo(root);
  assert.deepEqual(
    findings,
    [],
    `key-like values found: ${findings.map((f) => `${f.file}:${f.line} (${f.name})`).join(", ")}`,
  );
});

test("scanner detects planted key-like assignments and ignores placeholders", () => {
  // Built at runtime so this test file itself never contains a key-like
  // assignment that the scanner would (correctly) flag.
  const sample = ["a1b2c3d4e5f6", "g7h8i9j0k1l2"].join("");
  const hex = ["0123456789abcdef", "0123456789abcdef"].join("");
  const planted = [
    "const cfg = { TWITCH_CLIENT_SECRET: \"" + sample + "\" };",
    "STEAMGRIDDB_API_KEY=" + hex,
    "'" + hex + "' | npx wrangler secret put TWITCH_CLIENT_SECRET",
    'CLOUDFLARE_API_TOKEN="cf-' + sample + '"',
  ];
  for (const snippet of planted) {
    assert.ok(scanText(snippet).length >= 1, `must detect: ${snippet.slice(0, 40)}`);
  }
  const safe = [
    'TWITCH_CLIENT_ID: "fake-client-id"',
    'STEAMGRIDDB_API_KEY: "fake-sgdb-secret-value"',
    "TWITCH_CLIENT_SECRET=<TWITCH_CLIENT_SECRET>",
    `'<TWITCH_CLIENT_SECRET>' | npx wrangler secret put TWITCH_CLIENT_SECRET`,
    'RADIAL_IGDB_CLIENT_ID="test-id"',
  ];
  for (const snippet of safe) {
    assert.deepEqual(scanText(snippet), [], `must allow placeholder: ${snippet}`);
  }
});
