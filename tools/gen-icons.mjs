// Regenerates the ICONS registry inside crates/launcher-ui/ui/assets/icons.js
// from the individual SVG files in crates/launcher-ui/ui/assets/icons/.
//
//   node tools/gen-icons.mjs          rewrite the registry block
//   node tools/gen-icons.mjs --check  exit 1 if the registry is out of sync
//
// The SVG files are the single source of truth; the registry embeds their
// inner markup so the UI never needs runtime fetches or external requests.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const iconDir = path.join(repoRoot, "crates", "launcher-ui", "ui", "assets", "icons");
const registryFile = path.join(repoRoot, "crates", "launcher-ui", "ui", "assets", "icons.js");
const START = "  // <icons:registry>";
const END = "  // </icons:registry>";
const NAME_RE = /^[a-z0-9-]+$/;

export function buildRegistryBlock() {
  const files = readdirSync(iconDir).filter((file) => file.endsWith(".svg")).sort();
  const lines = [];
  for (const file of files) {
    const name = file.slice(0, -4);
    if (!NAME_RE.test(name)) throw new Error(`Invalid icon file name: ${file}`);
    const source = readFileSync(path.join(iconDir, file), "utf8").trim();
    const match = source.match(/^<svg\b[^>]*>([\s\S]*)<\/svg>$/);
    if (!match) throw new Error(`Invalid SVG root element: ${file}`);
    const body = match[1].replace(/\s*\n\s*/g, "").trim();
    if (!body) throw new Error(`Empty icon body: ${file}`);
    if (body.includes("'")) throw new Error(`Icon body must not contain single quotes: ${file}`);
    lines.push(`    "${name}": '${body}',`);
  }
  return `${START}\n  const ICONS = {\n${lines.join("\n")}\n  };\n${END}`;
}

export function expectedRegistrySource() {
  const current = readFileSync(registryFile, "utf8");
  const start = current.indexOf(START);
  const end = current.indexOf(END);
  if (start < 0 || end < 0 || end < start) {
    throw new Error("Registry markers are missing from assets/icons.js");
  }
  return current.slice(0, start) + buildRegistryBlock() + current.slice(end + END.length);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const expected = expectedRegistrySource();
  const current = readFileSync(registryFile, "utf8");
  if (process.argv.includes("--check")) {
    if (current !== expected) {
      console.error("assets/icons.js registry is out of sync with assets/icons/*.svg. Run: node tools/gen-icons.mjs");
      process.exit(1);
    }
    console.log("PASS: icon registry matches assets/icons/*.svg");
  } else if (current !== expected) {
    writeFileSync(registryFile, expected);
    console.log("Updated assets/icons.js registry from assets/icons/*.svg");
  } else {
    console.log("Icon registry already up to date");
  }
}
