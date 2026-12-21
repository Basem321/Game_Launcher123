// Pure designed-backdrop planner (no DOM): decides what the hero backdrop and
// hero fallback show when no validated wide hero image exists.
// Kinds, in priority order:
//   image            -> wide Hero asset (remote or local)
//   blurred-portrait -> portrait cover/poster blurred behind the UI
//   icon-gradient    -> game icon/logo on an accent + deterministic-hue gradient
//   hue-gradient     -> initials on a deterministic hue gradient (always exists)

export function deterministicHue(identity) {
  const text = String(identity || "").trim().toLowerCase();
  let hash = 5381;
  for (let i = 0; i < text.length; i += 1) {
    hash = ((hash * 33) ^ text.charCodeAt(i)) >>> 0;
  }
  return hash % 360;
}

export function initials(name) {
  const words = String(name || "")
    .replace(/[^\p{L}\p{N}\s]+/gu, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (!words.length) return "?";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return (words[0][0] + words[1][0]).toUpperCase();
}

function clean(value) {
  return String(value || "").trim();
}

export function backdropPlan(game, media = {}, opts = {}) {
  const identity = game?.UniqueId || game?.Name || "";
  const accent = clean(opts.accent) || "#E11D48";
  const hue = deterministicHue(identity);
  const label = initials(game?.Name);
  const wide = clean(media.HeroUrl) || clean(opts.localHeroPath);
  if (wide) return { kind: "image", url: wide, accent, hue, initials: label };
  const portrait =
    clean(media.CoverUrl) ||
    clean(media.PosterUrl) ||
    clean(media.LocalHeroPath) ||
    clean(opts.localPortrait);
  if (portrait) {
    return { kind: "blurred-portrait", url: portrait, accent, hue, initials: label };
  }
  const icon =
    clean(game?.IconDataUrl) ||
    clean(media.LogoUrl) ||
    clean(media.LocalLogoPath) ||
    clean(opts.icon);
  if (icon) return { kind: "icon-gradient", icon, accent, hue, initials: label };
  return { kind: "hue-gradient", accent, hue, initials: label };
}

/// CSS `background-image` value for designed (non-photo) backdrops.
export function designedBackdropCss(plan) {
  const hue = Number(plan?.hue ?? 0) % 360;
  const accent = clean(plan?.accent) || "#E11D48";
  if (plan?.kind === "blurred-portrait" && clean(plan.url)) {
    const escaped = clean(plan.url).replace(/[\\"\n\r]/g, (ch) => `\\${ch}`);
    return `linear-gradient(120deg, hsla(${hue}, 45%, 14%, 0.92), rgba(7, 8, 11, 0.86)), url("${escaped}")`;
  }
  if (plan?.kind === "icon-gradient") {
    return `radial-gradient(circle at 30% 30%, ${accent}55, transparent 58%), linear-gradient(135deg, hsl(${hue}, 52%, 20%), hsl(${(hue + 42) % 360}, 48%, 9%))`;
  }
  return `radial-gradient(circle at 25% 25%, hsla(${(hue + 18) % 360}, 60%, 28%, 0.55), transparent 60%), linear-gradient(135deg, hsl(${hue}, 48%, 17%), hsl(${(hue + 36) % 360}, 44%, 8%))`;
}

/// Model for the hero fallback area: icon when one exists, otherwise
/// initials on a deterministic gradient. Never returns an empty model, so
/// the UI never shows a bare "no artwork" message while any asset exists.
export function heroFallbackModel(game, media = {}, opts = {}) {
  const plan = backdropPlan(game, media, opts);
  const accent = clean(opts.accent) || plan.accent;
  const hue = plan.hue;
  if (plan.kind === "icon-gradient") {
    return {
      kind: "icon",
      icon: plan.icon,
      initials: plan.initials,
      hue,
      accent,
      background: designedBackdropCss(plan),
    };
  }
  if (plan.kind === "image" || plan.kind === "blurred-portrait") {
    return {
      kind: "monogram",
      icon: "",
      initials: plan.initials,
      hue,
      accent,
      background: designedBackdropCss({ kind: "hue-gradient", accent, hue }),
    };
  }
  return {
    kind: "monogram",
    icon: "",
    initials: plan.initials,
    hue,
    accent,
    background: designedBackdropCss(plan),
  };
}
