// Media-merge & bounded background retry helpers for hero-media.js.
// Ensures transient/partial/Local results never clobber valid session art,
// video, or description, and retry automatically without a restart.

const MEDIA_RETRY_DELAYS_MS = [15_000, 60_000, 180_000];
const mediaBgRetries = new Map();
const mediaBgTimers = new Map();

export function mediaNeedsRetry(media) {
  if (!media) return true;
  if (media.Retryable === true) return true;
  const hasImg = Boolean(media.CoverUrl || media.HeroUrl || media.PosterUrl || media.LocalHeroPath);
  return String(media.Source || "").toLowerCase() === "local" && !hasImg;
}

export function mergePreservingMedia(prev, next) {
  if (!prev) return next;
  const prevHasImg = Boolean(prev.CoverUrl || prev.HeroUrl || prev.PosterUrl || prev.LocalHeroPath);
  const nextHasImg = Boolean(next.CoverUrl || next.HeroUrl || next.PosterUrl || next.LocalHeroPath);
  const prevHasVid = Boolean(prev.VideoUrl || (prev.VideoIds || []).length);
  const nextHasVid = Boolean(next.VideoUrl || (next.VideoIds || []).length);
  if ((prevHasImg && !nextHasImg) || (prevHasVid && !nextHasVid)) {
    return {
      ...prev,
      ...next,
      CoverUrl: next.CoverUrl || prev.CoverUrl || "",
      HeroUrl: next.HeroUrl || prev.HeroUrl || "",
      PosterUrl: next.PosterUrl || prev.PosterUrl || "",
      LocalHeroPath: next.LocalHeroPath || prev.LocalHeroPath || "",
      VideoUrl: next.VideoUrl || prev.VideoUrl || "",
      VideoType: next.VideoType || prev.VideoType || "",
      VideoSource: next.VideoSource || prev.VideoSource || "",
      VideoIds: (next.VideoIds || []).length ? next.VideoIds : (prev.VideoIds || []),
      Description: next.Description || prev.Description || "",
    };
  }
  return next;
}

export function scheduleMediaRetry(uniqueId, media, retryFn) {
  if (!mediaNeedsRetry(media)) {
    mediaBgRetries.delete(uniqueId);
    const timer = mediaBgTimers.get(uniqueId);
    if (timer != null) { clearTimeout(timer); mediaBgTimers.delete(uniqueId); }
    return;
  }
  const count = mediaBgRetries.get(uniqueId) || 0;
  if (count >= MEDIA_RETRY_DELAYS_MS.length || mediaBgTimers.has(uniqueId)) return;
  mediaBgRetries.set(uniqueId, count + 1);
  const timer = setTimeout(() => {
    mediaBgTimers.delete(uniqueId);
    retryFn();
  }, MEDIA_RETRY_DELAYS_MS[count]);
  mediaBgTimers.set(uniqueId, timer);
}
