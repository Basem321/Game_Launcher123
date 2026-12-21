import { MAX_RESPONSE_BYTES, SCHEMA_VERSION } from "./config.js";

export function jsonResponse(body, status = 200, extraHeaders = {}) {
  const text = JSON.stringify(body);
  if (new TextEncoder().encode(text).length > MAX_RESPONSE_BYTES) {
    return new Response(JSON.stringify({ schema: SCHEMA_VERSION, error: "response_too_large" }), {
      status: 500,
      headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" },
    });
  }
  return new Response(text, {
    status,
    headers: {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
      "X-Radial-Schema": String(SCHEMA_VERSION),
      ...extraHeaders,
    },
  });
}

export function errorResponse(status, error, retryAfterSec) {
  const headers = {};
  if (retryAfterSec) headers["Retry-After"] = String(Math.max(1, Math.min(3600, retryAfterSec)));
  return jsonResponse({ schema: SCHEMA_VERSION, error }, status, headers);
}
