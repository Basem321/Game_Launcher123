#!/usr/bin/env node
// Generates docs/UNSAFE_INVENTORY.md: a lexical inventory of every `unsafe`
// keyword in crates/**/*.rs (outside comments and string literals), grouped by
// file and enclosing function. Run with --check in CI to fail on drift.
import { readFileSync, writeFileSync, existsSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve, relative, extname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const outPath = join(root, "docs", "UNSAFE_INVENTORY.md");
const checkOnly = process.argv.includes("--check");

function collectRs(dir, out = []) {
  for (const name of readdirSync(dir)) {
    if (name === "target" || name === "node_modules") continue;
    const full = join(dir, name);
    if (statSync(full).isDirectory()) collectRs(full, out);
    else if (extname(name) === ".rs") out.push(full);
  }
  return out;
}

// Replace comments and string/char literals with spaces, keeping newlines and
// column positions so line numbers stay accurate.
function stripNonCode(source) {
  const out = [];
  let i = 0;
  const n = source.length;
  const blank = (ch) => (ch === "\n" ? "\n" : " ");
  while (i < n) {
    const c = source[i];
    const next = source[i + 1];
    if (c === "/" && next === "/") {
      while (i < n && source[i] !== "\n") { out.push(" "); i++; }
      continue;
    }
    if (c === "/" && next === "*") {
      let depth = 1;
      out.push("  "); i += 2;
      while (i < n && depth > 0) {
        if (source[i] === "/" && source[i + 1] === "*") { depth++; out.push("  "); i += 2; }
        else if (source[i] === "*" && source[i + 1] === "/") { depth--; out.push("  "); i += 2; }
        else { out.push(blank(source[i])); i++; }
      }
      continue;
    }
    // Raw strings: r"..." / r#"..."# / br#"..."# / cr#"..."#
    const rawMatch = /^(?:b|c)?r(#*)"/.exec(source.slice(i, i + 260));
    if (rawMatch && (i === 0 || !/[A-Za-z0-9_]/.test(source[i - 1]))) {
      const hashes = rawMatch[1];
      const endToken = `"${hashes}`;
      const startLen = rawMatch[0].length;
      for (let k = 0; k < startLen; k++) out.push(" ");
      i += startLen;
      while (i < n) {
        if (source.startsWith(endToken, i)) {
          for (let k = 0; k < endToken.length; k++) out.push(" ");
          i += endToken.length;
          break;
        }
        out.push(blank(source[i])); i++;
      }
      continue;
    }
    if (c === '"') {
      out.push(" "); i++;
      while (i < n && source[i] !== '"') {
        if (source[i] === "\\" && i + 1 < n) { out.push(" ", blank(source[i + 1])); i += 2; continue; }
        out.push(blank(source[i])); i++;
      }
      if (i < n) { out.push(" "); i++; }
      continue;
    }
    if (c === "'") {
      // Char literal ('x', '\n', '\u{..}') vs lifetime ('a, 'static).
      let end = -1;
      if (source[i + 1] === "\\") {
        const close = source.indexOf("'", i + 2);
        if (close > i && close - i <= 12) end = close;
      } else if (source[i + 2] === "'" && source[i + 1] !== "\n") {
        end = i + 2;
      }
      if (end > 0) {
        for (let k = i; k <= end; k++) out.push(" ");
        i = end + 1;
        continue;
      }
    }
    out.push(c); i++;
  }
  return out.join("");
}

function classify(_line, _matchIndex, after) {
  if (/\bunsafe\s+(?:extern\s+(?:[A-Za-z0-9_]+|\s)+)?fn\b/.test(after)) return "fn";
  if (/\bunsafe\s+impl\b/.test(after)) return "impl";
  if (/\bunsafe\s+trait\b/.test(after)) return "trait";
  if (/\bunsafe\s+extern\s*\{/.test(after)) return "extern-block";
  return "block";
}

const files = collectRs(join(root, "crates")).sort();
const rows = [];
let total = 0;
const kindTotals = { block: 0, fn: 0, impl: 0, trait: 0, "extern-block": 0 };
let filesWithUnsafe = 0;

for (const file of files) {
  const rel = relative(root, file).replace(/\\/g, "/");
  const code = stripNonCode(readFileSync(file, "utf8"));
  const codeLines = code.split(/\r?\n/);
  const groups = new Map();
  let currentFn = "<top>";
  let fileTotal = 0;
  for (let idx = 0; idx < codeLines.length; idx++) {
    const line = codeLines[idx];
    const fnMatch = /\bfn\s+([A-Za-z_][A-Za-z0-9_]*)/.exec(line);
    const re = /\bunsafe\b/g;
    let m;
    while ((m = re.exec(line)) !== null) {
      const fnHere = /\bunsafe\s+(?:extern\s+(?:[A-Za-z0-9_]+|\s)+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/.exec(line);
      if (fnHere) currentFn = fnHere[1];
      else if (fnMatch && !/\bunsafe\b/.test(line.slice(0, fnMatch.index))) currentFn = fnMatch[1];
      const fnName = fnHere ? fnHere[1] : currentFn;
      const kind = classify(line, m.index, line.slice(m.index));
      const key = `${fnName}\u0000${kind}`;
      if (!groups.has(key)) groups.set(key, { fn: fnName, kind, lines: [] });
      groups.get(key).lines.push(idx + 1);
      fileTotal++;
      kindTotals[kind]++;
    }
    if (fnMatch && !/\bunsafe\b/.test(line)) currentFn = fnMatch[1];
  }
  if (fileTotal > 0) {
    filesWithUnsafe++;
    total += fileTotal;
    for (const g of groups.values()) rows.push({ rel, ...g, count: g.lines.length });
  }
}

const lines = [];
lines.push("# Unsafe Inventory");
lines.push("");
lines.push("Generated by `tools/gen-unsafe-inventory.mjs`; do not edit by hand.");
lines.push("CI runs `node tools/gen-unsafe-inventory.mjs --check` and fails when this file is stale.");
lines.push("");
lines.push("Lexical scan of `crates/**/*.rs` after stripping comments and string/char literals.");
lines.push("Each `unsafe` keyword (block, fn, impl, trait, extern block) is listed with its");
lines.push("enclosing function (nearest preceding `fn` in the same file; `<top>` when none).");
lines.push("This is an inventory for review, not a safety proof: every new FFI block still");
lines.push("needs documented preconditions and failure behavior in code review.");
lines.push("");
lines.push(`- Rust files scanned: ${files.length}`);
lines.push(`- Files containing \`unsafe\`: ${filesWithUnsafe}`);
lines.push(`- Total \`unsafe\` occurrences: ${total}`);
lines.push(
  `- By kind: block ${kindTotals.block}, fn ${kindTotals.fn}, impl ${kindTotals.impl}, ` +
  `trait ${kindTotals.trait}, extern-block ${kindTotals["extern-block"]}`
);
lines.push("");
lines.push("| File | Function | Kind | Count | Lines |");
lines.push("|---|---|---|---:|---|");
for (const row of rows) {
  lines.push(`| \`${row.rel}\` | \`${row.fn}\` | ${row.kind} | ${row.count} | ${row.lines.join(", ")} |`);
}
lines.push("");
const generated = lines.join("\n");

if (checkOnly) {
  if (!existsSync(outPath)) {
    console.error("docs/UNSAFE_INVENTORY.md is missing; run node tools/gen-unsafe-inventory.mjs");
    process.exit(1);
  }
  const existing = readFileSync(outPath, "utf8").replace(/\r\n/g, "\n");
  if (existing !== generated) {
    console.error(
      `docs/UNSAFE_INVENTORY.md is stale (current scan: ${total} occurrences in ${filesWithUnsafe} files). ` +
      "Run node tools/gen-unsafe-inventory.mjs and commit the result."
    );
    process.exit(1);
  }
  console.log(`Unsafe inventory OK: ${total} occurrences in ${filesWithUnsafe} files (${files.length} scanned).`);
} else {
  writeFileSync(outPath, generated, "utf8");
  console.log(`Wrote docs/UNSAFE_INVENTORY.md: ${total} occurrences in ${filesWithUnsafe} files (${files.length} scanned).`);
}
