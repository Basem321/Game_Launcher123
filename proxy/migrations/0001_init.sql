-- D1 durable cache for the Radial media Worker.
-- KV is intentionally not used for durable cache writes (free plan: 1,000 KV writes/day).
CREATE TABLE IF NOT EXISTS cache (
  key TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  body TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cache_expires_at ON cache (expires_at);
