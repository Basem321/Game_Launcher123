import { SGDB_IMAGE_HOSTS } from "./config.js";
import { normalizeTitleKey } from "./validate.js";

export function validImageId(value) {
  return typeof value === "string" && /^[A-Za-z0-9_-]{1,120}$/.test(value);
}

export function yearFromUnix(seconds) {
  const n = Number(seconds);
  if (!Number.isFinite(n) || n <= 0) return null;
  const year = new Date(n * 1000).getUTCFullYear();
  return Number.isFinite(year) && year >= 1950 && year <= 2100 ? year : null;
}

export function boundedText(value, max = 300) {
  if (typeof value !== "string") return "";
  return value.replace(/[\u0000-\u001f\u007f]/g, " ").trim().slice(0, max);
}

export function normalizeIgdbGame(raw, requestedId) {
  if (!raw || typeof raw !== "object") return null;
  const id = Number(raw.id);
  if (!Number.isSafeInteger(id) || id <= 0) return null;
  const genres = Array.isArray(raw.genres)
    ? raw.genres.map((g) => boundedText(g && g.name, 80)).filter(Boolean).slice(0, 12)
    : [];
  const companies = Array.isArray(raw.involved_companies) ? raw.involved_companies : [];
  const developers = [];
  const publishers = [];
  for (const item of companies.slice(0, 30)) {
    const name = boundedText(item && item.company && item.company.name, 120);
    if (!name) continue;
    if (item.developer === true && !developers.includes(name)) developers.push(name);
    if (item.publisher === true && !publishers.includes(name)) publishers.push(name);
  }
  const coverId = raw.cover && validImageId(raw.cover.image_id) ? raw.cover.image_id : null;
  const mapImages = (list) =>
    (Array.isArray(list) ? list : [])
      .filter((item) => item && validImageId(item.image_id))
      .slice(0, 8)
      .map((item) => ({
        imageId: item.image_id,
        width: Number.isFinite(Number(item.width)) ? Math.max(0, Math.trunc(Number(item.width))) : 0,
        height: Number.isFinite(Number(item.height)) ? Math.max(0, Math.trunc(Number(item.height))) : 0,
      }));
  const url = typeof raw.url === "string" && /^https:\/\/(www\.)?igdb\.com\//.test(raw.url)
    ? raw.url.slice(0, 300)
    : `https://www.igdb.com/games/${id}`;
  return {
    schema: 1,
    id: String(id),
    name: boundedText(raw.name, 200) || `IGDB ${requestedId || id}`,
    summary: boundedText(raw.summary, 4000),
    genres,
    releaseYear: yearFromUnix(raw.first_release_date),
    developers: developers.slice(0, 8),
    publishers: publishers.slice(0, 8),
    cover: coverId ? { imageId: coverId } : null,
    artworks: mapImages(raw.artworks),
    screenshots: mapImages(raw.screenshots),
    url,
  };
}

export function sgdbGameFromPayload(payload) {
  if (!payload || payload.success === false) return null;
  let data = payload.data;
  if (Array.isArray(data)) data = data[0];
  if (!data || typeof data !== "object") return null;
  const id = Number(data.id);
  if (!Number.isSafeInteger(id) || id <= 0) return null;
  return { gameId: String(id), name: boundedText(data.name, 200) };
}

export function sgdbAutocompleteMatch(payload, title) {
  const items = payload && Array.isArray(payload.data) ? payload.data : [];
  const key = normalizeTitleKey(title);
  if (!key) return null;
  let found = null;
  for (const item of items) {
    const id = Number(item && item.id);
    const name = boundedText(item && item.name, 200);
    if (!Number.isSafeInteger(id) || id <= 0 || !name) continue;
    if (normalizeTitleKey(name) !== key) continue;
    if (found && found.gameId !== String(id)) return null;
    found = { gameId: String(id), name };
  }
  return found;
}

export function allowedSgdbImage(raw) {
  if (typeof raw !== "string") return "";
  try {
    const parsed = new URL(raw.trim());
    if (parsed.protocol !== "https:" || parsed.username || parsed.password) return "";
    const host = parsed.hostname.toLowerCase();
    if (!SGDB_IMAGE_HOSTS.includes(host)) return "";
    return parsed.toString();
  } catch {
    return "";
  }
}

export function normalizeSgdbItems(payload, kind) {
  const items = payload && Array.isArray(payload.data) ? payload.data : [];
  const mapped = [];
  for (const item of items) {
    if (!item || typeof item !== "object") continue;
    if (item.nsfw === true || item.humor === true || item.epilepsy === true) continue;
    const url = allowedSgdbImage(item.url);
    if (!url) continue;
    const width = Number(item.width);
    const height = Number(item.height);
    const score = Number(item.score);
    if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) continue;
    if (kind === "heroes" && (width < 1280 || width / height < 1.3)) continue;
    if (kind === "grids" && height <= width) continue;
    mapped.push({
      url,
      width: Math.trunc(width),
      height: Math.trunc(height),
      style: boundedText(item.style, 32) || "unknown",
      score: Number.isFinite(score) ? Math.round(score * 100) / 100 : 0,
    });
  }
  mapped.sort((a, b) => b.score - a.score || b.width * b.height - a.width * a.height);
  return mapped.slice(0, 5);
}
