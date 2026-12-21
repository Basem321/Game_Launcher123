#!/usr/bin/env node
// Relative Markdown link checker for the curated documentation set.
// Fails (exit 1) when a local link or image target does not exist.
import { readFileSync, existsSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve, relative, extname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SKIP_DIRS = new Set([".git", "target", "node_modules", "artifacts", "dist", "evidence", ".workbuddy-ai"]);

function collectMarkdown(dir, out = []) {
  for (const name of readdirSync(dir)) {
    if (SKIP_DIRS.has(name)) continue;
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) collectMarkdown(full, out);
    else if (extname(name).toLowerCase() === ".md") out.push(full);
  }
  return out;
}

function stripFences(text) {
  const lines = text.split(/\r?\n/);
  let fenced = false;
  return lines
    .map((line) => {
      if (/^\s*(```|~~~)/.test(line)) {
        fenced = !fenced;
        return "";
      }
      if (fenced) return "";
      // Remove inline code spans so example links in backticks are ignored.
      return line.replace(/`[^`]*`/g, "");
    })
    .join("\n");
}

const files = collectMarkdown(root);
const broken = [];
let checked = 0;

for (const file of files) {
  const text = stripFences(readFileSync(file, "utf8"));
  const linkRe = /!?\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
  let m;
  while ((m = linkRe.exec(text)) !== null) {
    let target = m[1].trim();
    if (!target || /^(https?:|mailto:|tel:|data:|#)/i.test(target)) continue;
    target = target.replace(/^<|>$/g, "");
    const pathPart = decodeURIComponent(target.split("#")[0].split("?")[0]);
    if (!pathPart) continue;
    checked++;
    const resolved = pathPart.startsWith("/")
      ? join(root, pathPart.slice(1))
      : resolve(dirname(file), pathPart);
    if (!existsSync(resolved)) {
      broken.push(`${relative(root, file)} -> ${target}`);
    }
  }
}

if (broken.length > 0) {
  console.error(`Broken relative links (${broken.length}):`);
  for (const item of broken) console.error(`  ${item}`);
  process.exit(1);
}
console.log(`Documentation links OK: ${checked} relative links in ${files.length} Markdown files.`);
