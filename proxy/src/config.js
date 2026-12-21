export const SCHEMA_VERSION = 1;
export const MAX_TITLE_LENGTH = 120;
export const MAX_CANDIDATES = 5;
export const MAX_RESPONSE_BYTES = 48 * 1024;
export const MAX_UPSTREAM_BODY_BYTES = 512 * 1024;

export const TWITCH_TOKEN_URL = "https://id.twitch.tv/oauth2/token";
export const IGDB_BASE = "https://api.igdb.com/v4";
export const SGDB_BASE = "https://www.steamgriddb.com/api/v2";
export const IGDB_IMAGE_HOST = "images.igdb.com";
export const SGDB_IMAGE_HOSTS = ["cdn.steamgriddb.com", "cdn2.steamgriddb.com"];

export const DEFAULT_TTL = {
  matchHitSec: 30 * 24 * 3600,
  gameHitSec: 14 * 24 * 3600,
  gameStaleSec: 24 * 3600,
  sgdbMatchHitSec: 30 * 24 * 3600,
  sgdbArtHitSec: 14 * 24 * 3600,
  notFoundSec: 24 * 3600,
  errorSec: 60,
};

export const DEFAULT_LIMITS = {
  perIpPerMin: 120,
  perInstallPerMin: 240,
  dailyUpstreamBudget: 20000,
};

export const IGDB_GATE_DEFAULTS = {
  ratePerSec: 3,
  capacity: 3,
  maxConcurrent: 6,
  queueLimit: 32,
  queueTimeoutMs: 4000,
};

export const SGDB_GATE_DEFAULTS = {
  ratePerSec: 2,
  capacity: 2,
  maxConcurrent: 4,
  queueLimit: 24,
  queueTimeoutMs: 4000,
};

function intVar(env, name, fallback, min = 1, max = 1_000_000) {
  const raw = env && env[name];
  const value = Number.parseInt(String(raw ?? ""), 10);
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, value));
}

function boolVar(env, name) {
  const raw = String((env && env[name]) ?? "").trim().toLowerCase();
  return raw === "1" || raw === "true" || raw === "yes";
}

export function configFromEnv(env) {
  const e = env || {};
  return {
    maintenance: boolVar(e, "MAINTENANCE"),
    ttl: {
      matchHitSec: intVar(e, "TTL_MATCH_HIT_SEC", DEFAULT_TTL.matchHitSec, 60, 365 * 86400),
      gameHitSec: intVar(e, "TTL_GAME_HIT_SEC", DEFAULT_TTL.gameHitSec, 60, 365 * 86400),
      gameStaleSec: intVar(e, "TTL_GAME_STALE_SEC", DEFAULT_TTL.gameStaleSec, 0, 7 * 86400),
      sgdbMatchHitSec: intVar(e, "TTL_SGDB_MATCH_HIT_SEC", DEFAULT_TTL.sgdbMatchHitSec, 60, 365 * 86400),
      sgdbArtHitSec: intVar(e, "TTL_SGDB_ART_HIT_SEC", DEFAULT_TTL.sgdbArtHitSec, 60, 365 * 86400),
      notFoundSec: intVar(e, "TTL_NOT_FOUND_SEC", DEFAULT_TTL.notFoundSec, 60, 7 * 86400),
      errorSec: intVar(e, "TTL_ERROR_SEC", DEFAULT_TTL.errorSec, 1, 60),
    },
    limits: {
      perIpPerMin: intVar(e, "RATE_LIMIT_PER_IP", DEFAULT_LIMITS.perIpPerMin, 1, 100000),
      perInstallPerMin: intVar(e, "RATE_LIMIT_PER_INSTALL", DEFAULT_LIMITS.perInstallPerMin, 1, 100000),
      dailyUpstreamBudget: intVar(e, "DAILY_UPSTREAM_BUDGET", DEFAULT_LIMITS.dailyUpstreamBudget, 1, 100000),
    },
    igdbConfigured: Boolean(
      String(e.TWITCH_CLIENT_ID ?? "").trim() && String(e.TWITCH_CLIENT_SECRET ?? "").trim(),
    ),
    sgdbConfigured: Boolean(String(e.STEAMGRIDDB_API_KEY ?? "").trim()),
  };
}
