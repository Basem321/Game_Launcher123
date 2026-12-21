// Shared key-like-string scanner (no network, never prints values).
// Used by tools/test-no-committed-secrets.mjs and tools/check-committed-secrets.mjs.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { extname, join, relative } from "node:path";

const KEY_NAMES = [
  "TWITCH_CLIENT_ID",
  "TWITCH_CLIENT_SECRET",
  "STEAMGRIDDB_API_KEY",
  "IGDB_CLIENT_ID",
  "IGDB_CLIENT_SECRET",
  "STEAMGRIDDB_KEY",
  "RADIAL_IGDB_CLIENT_ID",
  "RADIAL_IGDB_CLIENT_SECRET",
  "RADIAL_STEAMGRIDDB_API_KEY",
  "CLOUDFLARE_API_TOKEN",
  "CF_API_TOKEN",
].join("|");

const QUOTED_ASSIGN = new RegExp(
  `(?<name>${KEY_NAMES})\\s*[:=]\\s*["'](?<value>[A-Za-z0-9_\\-]{16,})["']`,
  "g",
);
const UNQUOTED_ASSIGN = new RegExp(
  `(?<name>${KEY_NAMES})\\s*=\\s*(?<value>[A-Za-z0-9_\\-]{20,})(?![A-Za-z0-9_\\-])`,
  "g",
);
const PIPED_SECRET = new RegExp(
  `["'](?<value>[A-Za-z0-9_\\-]{16,})["']\\s*\\|\\s*(?:npx\\s+)?wrangler\\s+secret\\s+put\\s+(?<name>${KEY_NAMES})`,
  "g",
);

const SKIP_DIRS = new Set([
  ".git",
  "target",
  "node_modules",
  "dist",
  "artifacts",
  "evidence",
  ".workbuddy-ai",
  ".wrangler",
]);
const TEXT_EXTENSIONS = new Set([
  ".rs",
  ".js",
  ".mjs",
  ".cjs",
  ".json",
  ".toml",
  ".md",
  ".ps1",
  ".sh",
  ".sql",
  ".iss",
  ".txt",
  ".yml",
  ".yaml",
  ".html",
  ".css",
  ".example",
]);
const SKIP_FILES = new Set(["Cargo.lock", "package-lock.json"]);

function isPlaceholder(value) {
  const lower = value.toLowerCase();
  if (value.startsWith("<") && value.endsWith(">")) return true;
  if (lower.startsWith("fake") || lower.startsWith("test") || lower.startsWith("mock")) return true;
  if (lower.startsWith("example") || lower.startsWith("dummy") || lower.startsWith("your")) return true;
  if (lower.includes("placeholder") || lower.includes("replace") || lower.includes("redacted")) return true;
  if (lower === "changeme" || lower === "none" || lower === "empty") return true;
  return false;
}

export function scanText(text, file = "<memory>") {
  const findings = [];
  for (const pattern of [QUOTED_ASSIGN, UNQUOTED_ASSIGN, PIPED_SECRET]) {
    pattern.lastIndex = 0;
    for (const match of text.matchAll(pattern)) {
      const value = match.groups.value || "";
      if (isPlaceholder(value)) continue;
      const line = text.slice(0, match.index).split("\n").length;
      findings.push({ file, line, name: match.groups.name });
    }
  }
  return findings;
}

function shouldScan(file) {
  if (SKIP_FILES.has(file)) return false;
  const ext = extname(file).toLowerCase();
  if (TEXT_EXTENSIONS.has(ext)) return true;
  return ["build.ps1", "Cargo.toml", "deny.toml", "opencode.json"].includes(file);
}

export function scanRepo(root) {
  const findings = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (entry.isDirectory()) {
        if (SKIP_DIRS.has(entry.name)) continue;
        walk(join(dir, entry.name));
        continue;
      }
      if (!entry.isFile()) continue;
      const full = join(dir, entry.name);
      if (!shouldScan(entry.name)) continue;
      if (statSync(full).size > 1_500_000) continue;
      let text = "";
      try {
        text = readFileSync(full, "utf8");
      } catch {
        continue;
      }
      for (const finding of scanText(text, relative(root, full).replaceAll("\\", "/"))) {
        findings.push(finding);
      }
    }
  };
  walk(root);
  return findings;
}
