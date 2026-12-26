// Strict Demo/Playtest/Beta base-title matching for inherited media.
// Mirrors radial_core::naming::{demo_base_candidate_title, strict_title_equal}
// (the same rule the poster pipeline uses for base-game art).

const DEMO_TAGS = new Set(["demo", "playtest", "beta"]);

/// Lowercase alphanumeric word tokens; edition words are never stripped.
export function titleTokens(value) {
  return String(value || "")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
}

/// Strict full-title equality: identical non-empty token sequence (case and
/// punctuation/spacing insensitive, no fuzzy similarity, no prefix match).
export function strictTitleEqual(a, b) {
  const ta = titleTokens(a);
  const tb = titleTokens(b);
  return ta.length > 0 && ta.length === tb.length && ta.every((t, i) => t === tb[i]);
}

/// For `X Demo` / `X Playtest` / `X Beta` (or parenthesized suffix), returns
/// `X` trimmed of trailing delimiters. Returns null for other names.
export function demoBaseCandidateTitle(name) {
  const trimmed = String(name || "").trim();
  if (!trimmed) return null;
  let stripped = null;
  if (trimmed.endsWith(")")) {
    const open = trimmed.lastIndexOf("(");
    const inner = open >= 0 ? trimmed.slice(open + 1, -1).trim().toLowerCase() : "";
    if (open >= 0 && DEMO_TAGS.has(inner)) stripped = trimmed.slice(0, open).trimEnd();
  } else {
    const match = trimmed.match(/^(.*)\s+(\S+)$/s);
    if (match && DEMO_TAGS.has(match[2].toLowerCase())) stripped = match[1].trimEnd();
  }
  if (stripped == null) return null;
  const base = stripped.replace(/[:|\-–—\s]+$/u, "").trimEnd();
  return titleTokens(base).length ? base : null;
}

/// True when a cached media entry is the base game's media for a
/// Demo/Playtest/Beta: the demo name minus its tag strictly equals the cached
/// entry's full title and the entry AppId is a real non-480 Steam AppID.
export function demoBaseMediaMatch(game, entry) {
  const base = demoBaseCandidateTitle(game?.Name);
  if (!base) return false;
  const appId = String(entry?.AppId || "").trim();
  if (!/^\d+$/.test(appId) || appId === "0" || appId === "480") return false;
  return strictTitleEqual(base, entry?.Title);
}
