// Offline contract tests for rescan -> poster recheck wiring and safe migration.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const root = new URL("../", import.meta.url);
const read = (rel) => readFileSync(new URL(rel, root), "utf8");

test("rescan_game_media marks full poster recheck without deleting working art", () => {
  const resolveSrc = read("crates/launcher-ui/src/media_resolve.rs");
  const rescanBlock = resolveSrc.slice(resolveSrc.indexOf("if rescan {"), resolveSrc.indexOf("let media = resolver.resolve"));
  assert.ok(rescanBlock.includes("mark_full_recheck"), "rescan branch must mark poster full recheck");
  assert.ok(!rescanBlock.includes("invalidate"), "rescan must not invalidate working sidecar before replacement");
  const cmdSrc = read("crates/launcher-ui/src/media_commands.rs");
  assert.ok(cmdSrc.includes("rescan_game_media"), "rescan command exists");
});

test("card UI passes recheck to get_card_artwork and Rescan Media requests full recheck", () => {
  const artJs = read("crates/launcher-ui/ui/modules/card-artwork.js");
  const modalsJs = read("crates/launcher-ui/ui/modules/modals.js");
  const cmdRs = read("crates/launcher-ui/src/artwork_commands.rs");
  assert.ok(/get_card_artwork[\s\S]{0,220}recheck:/.test(artJs), "card-artwork sends recheck to backend");
  assert.ok(/radial-artwork-invalidate[\s\S]{0,120}recheck: true/.test(modalsJs), "Rescan Media requests recheck");
  assert.ok(/detail\??\.recheck/.test(artJs), "artwork invalidation handler honors recheck flag");
  assert.ok(artJs.includes('"Recovered"'), "frontend keeps Recovered entries retrying until replaced");
  assert.ok(cmdRs.includes("recheck: Option<bool>"), "get_card_artwork accepts optional recheck flag");
});

test("orphan recovery never fabricates provider or header.jpg URL at startup", () => {
  const mig = read("crates/launcher-ui/src/artwork_migration.rs");
  const start = mig.indexOf("pub(crate) fn recover_orphaned_artwork_in");
  const end = mig.indexOf("#[cfg(test)]", start);
  const body = mig.slice(start, end === -1 ? undefined : end);
  assert.ok(!body.includes("header.jpg"), "must not invent header.jpg sourceUrl");
  assert.ok(!body.includes('"provider": "Recovered"'), "must not write unrecorded Recovered provider");
});

test("companion store classifies with shared roots and runs one-time link recheck", () => {
  const store = read("crates/launcher-ui/src/companion_store.rs");
  assert.ok(store.includes("classify_companion_in_library_with"), "uses shared-folder-aware classification");
  assert.ok(store.includes("shared_folder_roots"), "supplies known + library roots");
  const lookupStart = store.indexOf("pub fn lookup_link_in");
  const lookupBody = store.slice(lookupStart, lookupStart + 600);
  assert.ok(lookupBody.includes("recheck_saved_links"), "lookup_link_in ensures one-time link recheck");
});
