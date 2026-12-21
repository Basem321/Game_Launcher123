#!/usr/bin/env node
// Fails when a key-like provider secret is committed in the repository.
// Prints only file, line and key name — never the matched value.
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { scanRepo } from "./secret-scan.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const findings = scanRepo(root);
if (findings.length === 0) {
  console.log("PASS: no key-like secrets found in tracked source and docs.");
  process.exit(0);
}
console.error("Key-like secret detected (values are never printed):");
for (const finding of findings) {
  console.error(`  ${finding.file}:${finding.line} (${finding.name})`);
}
console.error("Remove the value, rotate the key, and keep secrets only in `wrangler secret put`.");
process.exit(1);
