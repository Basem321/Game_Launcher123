import { MAX_TITLE_LENGTH } from "./config.js";

const CONTROL_CHARS = /[\u0000-\u001f\u007f]/;
const UNSAFE_QUERY_CHARS = /["\\]/;

export function validateTitle(raw) {
  if (typeof raw !== "string") return { ok: false, error: "title is required" };
  const title = raw.trim();
  if (title.length === 0) return { ok: false, error: "title is required" };
  if (title.length > MAX_TITLE_LENGTH) return { ok: false, error: "title is too long" };
  if (CONTROL_CHARS.test(title) || UNSAFE_QUERY_CHARS.test(title)) {
    return { ok: false, error: "title contains invalid characters" };
  }
  return { ok: true, value: title };
}

export function validateOptionalText(raw, maxLength, field) {
  if (raw === null || raw === undefined || String(raw).trim() === "") {
    return { ok: true, value: "" };
  }
  if (typeof raw !== "string") return { ok: false, error: `${field} is invalid` };
  const value = raw.trim();
  if (value.length > maxLength || CONTROL_CHARS.test(value) || /["\\]/.test(value)) {
    return { ok: false, error: `${field} is invalid` };
  }
  return { ok: true, value };
}

export function validateYear(raw) {
  if (raw === null || raw === undefined || String(raw).trim() === "") {
    return { ok: true, value: null };
  }
  const text = String(raw).trim();
  if (!/^\d{4}$/.test(text)) return { ok: false, error: "year is invalid" };
  const year = Number.parseInt(text, 10);
  if (year < 1950 || year > 2100) return { ok: false, error: "year is invalid" };
  return { ok: true, value: year };
}

export function validateSteamId(raw) {
  if (raw === null || raw === undefined || String(raw).trim() === "") {
    return { ok: true, value: null };
  }
  const text = String(raw).trim();
  if (!/^\d{1,10}$/.test(text)) return { ok: false, error: "steam app id is invalid" };
  const value = Number.parseInt(text, 10);
  if (!Number.isSafeInteger(value) || value <= 0 || value === 480) {
    return { ok: false, error: "steam app id is invalid" };
  }
  return { ok: true, value: String(value) };
}

export function validateNumericId(raw) {
  const text = String(raw ?? "").trim();
  if (!/^\d{1,12}$/.test(text)) return { ok: false, error: "id is invalid" };
  const value = Number.parseInt(text, 10);
  if (!Number.isSafeInteger(value) || value <= 0) return { ok: false, error: "id is invalid" };
  return { ok: true, value: String(value) };
}

export function validateInstallId(raw) {
  if (typeof raw !== "string") return "";
  const value = raw.trim();
  return /^[A-Za-z0-9_-]{8,64}$/.test(value) ? value : "";
}

export function normalizeTitleKey(raw) {
  return String(raw || "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

export function titleSimilarity(a, b) {
  const left = normalizeTitleKey(a);
  const right = normalizeTitleKey(b);
  if (!left || !right) return 0;
  if (left === right) return 1;
  const ls = new Set(left.split(" "));
  const rs = new Set(right.split(" "));
  let inter = 0;
  for (const token of ls) if (rs.has(token)) inter += 1;
  const union = ls.size + rs.size - inter;
  return union > 0 ? inter / union : 0;
}
