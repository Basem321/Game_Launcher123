import { IGDB_GATE_DEFAULTS, SGDB_GATE_DEFAULTS } from "./config.js";

// Pure token bucket + bounded concurrency/queue gate. Used by the
// SQLite-backed Durable Object classes below and unit-tested directly.
export class TokenBucket {
  constructor(ratePerSec, capacity, nowMs = 0) {
    this.ratePerSec = ratePerSec;
    this.capacity = capacity;
    this.tokens = capacity;
    this.lastRefillMs = nowMs;
  }

  refill(nowMs) {
    if (nowMs <= this.lastRefillMs) return;
    const elapsedSec = (nowMs - this.lastRefillMs) / 1000;
    this.tokens = Math.min(this.capacity, this.tokens + elapsedSec * this.ratePerSec);
    this.lastRefillMs = nowMs;
  }

  take(nowMs) {
    this.refill(nowMs);
    if (this.tokens >= 1) {
      this.tokens -= 1;
      return true;
    }
    return false;
  }

  msUntilToken(nowMs) {
    this.refill(nowMs);
    if (this.tokens >= 1) return 0;
    return Math.ceil(((1 - this.tokens) / this.ratePerSec) * 1000);
  }

  snapshot() {
    return { tokens: this.tokens, lastRefillMs: this.lastRefillMs };
  }

  restore(saved) {
    if (!saved) return;
    if (Number.isFinite(saved.tokens)) this.tokens = Math.max(0, Math.min(this.capacity, saved.tokens));
    if (Number.isFinite(saved.lastRefillMs)) this.lastRefillMs = saved.lastRefillMs;
  }
}

export class GateCore {
  constructor(options = {}) {
    const opts = { ...IGDB_GATE_DEFAULTS, ...options };
    this.ratePerSec = opts.ratePerSec;
    this.capacity = opts.capacity;
    this.maxConcurrent = opts.maxConcurrent;
    this.queueLimit = opts.queueLimit;
    this.queueTimeoutMs = opts.queueTimeoutMs;
    this.bucket = new TokenBucket(opts.ratePerSec, opts.capacity, opts.nowMs ?? 0);
    this.inFlight = 0;
    this.waiters = [];
  }

  canStart(nowMs) {
    this.bucket.refill(nowMs);
    return this.inFlight < this.maxConcurrent && this.bucket.tokens >= 1;
  }

  startNow(nowMs) {
    if (!this.canStart(nowMs)) return false;
    this.bucket.tokens -= 1;
    this.inFlight += 1;
    return true;
  }

  enqueue(nowMs, resolve, reject, setTimer, clearTimer) {
    if (this.waiters.length >= this.queueLimit) {
      reject({ reason: "queue_full", retryAfterSec: 5 });
      return;
    }
    const waiter = { resolve, reject, timer: null };
    waiter.timer = setTimer(() => {
      const index = this.waiters.indexOf(waiter);
      if (index >= 0) this.waiters.splice(index, 1);
      reject({ reason: "queue_timeout", retryAfterSec: 2 });
    }, this.queueTimeoutMs);
    this.waiters.push(waiter);
    this.drain(nowMs, clearTimer);
  }

  drain(nowMs, clearTimer) {
    while (this.waiters.length > 0 && this.canStart(nowMs)) {
      const waiter = this.waiters.shift();
      if (waiter.timer !== null && clearTimer) clearTimer(waiter.timer);
      this.bucket.tokens -= 1;
      this.inFlight += 1;
      waiter.resolve(true);
    }
  }

  release(nowMs, clearTimer) {
    if (this.inFlight > 0) this.inFlight -= 1;
    this.drain(nowMs, clearTimer);
  }

  snapshot(nowMs) {
    this.bucket.refill(nowMs);
    return {
      tokens: this.bucket.tokens,
      lastRefillMs: this.bucket.lastRefillMs,
      inFlight: this.inFlight,
      queued: this.waiters.length,
    };
  }
}

function gateConfig(env, prefix, defaults) {
  const read = (name, fallback) => {
    const raw = env && env[`${prefix}_${name}`];
    const value = Number.parseInt(String(raw ?? ""), 10);
    return Number.isFinite(value) && value > 0 ? value : fallback;
  };
  return {
    ratePerSec: read("RATE_PER_SEC", defaults.ratePerSec),
    capacity: read("CAPACITY", defaults.capacity),
    maxConcurrent: read("MAX_CONCURRENT", defaults.maxConcurrent),
    queueLimit: read("QUEUE_LIMIT", defaults.queueLimit),
    queueTimeoutMs: read("QUEUE_TIMEOUT_MS", defaults.queueTimeoutMs),
  };
}

function utcDay(nowMs) {
  return new Date(nowMs).toISOString().slice(0, 10);
}

function jsonResponse(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" },
  });
}

export function createDurableGateClass(prefix, defaults) {
  return class DurableGate {
    constructor(state, env) {
      this.state = state;
      this.env = env;
      this.core = new GateCore(gateConfig(env, prefix, defaults));
      this.loaded = null;
      this.budget = { day: "", count: 0 };
    }

    async ensureLoaded() {
      if (!this.loaded) {
        this.loaded = (async () => {
          try {
            const saved = await this.state.storage.get("gate");
            if (saved) {
              this.core.bucket.restore(saved.bucket);
              if (saved.budget && typeof saved.budget.day === "string") {
                this.budget = { day: saved.budget.day, count: Number(saved.budget.count) || 0 };
              }
            }
          } catch {
            // Start fresh if storage is unavailable.
          }
        })();
      }
      await this.loaded;
    }

    async persist() {
      try {
        await this.state.storage.put("gate", {
          bucket: this.core.bucket.snapshot(),
          budget: this.budget,
        });
      } catch {
        // Persistence failures must not break the gate.
      }
    }

    budgetLimit() {
      const raw = Number.parseInt(String((this.env && this.env[`${prefix}_DAILY_BUDGET`]) ?? ""), 10);
      if (Number.isFinite(raw) && raw > 0) return raw;
      const fallback = Number.parseInt(String((this.env && this.env.DAILY_UPSTREAM_BUDGET) ?? ""), 10);
      return Number.isFinite(fallback) && fallback > 0 ? fallback : 20000;
    }

    async acquire() {
      await this.ensureLoaded();
      const now = Date.now();
      const day = utcDay(now);
      if (this.budget.day !== day) this.budget = { day, count: 0 };
      if (this.budget.count >= this.budgetLimit()) {
        return { status: 503, body: { ok: false, reason: "budget_exhausted" }, retryAfter: 3600 };
      }
      if (this.core.startNow(now)) {
        this.budget.count += 1;
        await this.persist();
        return { status: 200, body: { ok: true } };
      }
      try {
        await new Promise((resolve, reject) =>
          this.core.enqueue(now, resolve, reject, setTimeout, clearTimeout),
        );
        this.budget.count += 1;
        await this.persist();
        return { status: 200, body: { ok: true } };
      } catch (error) {
        const retry = Number(error && error.retryAfterSec) || 2;
        return {
          status: 503,
          body: { ok: false, reason: (error && error.reason) || "queue_timeout" },
          retryAfter: retry,
        };
      }
    }

    async release() {
      await this.ensureLoaded();
      this.core.release(Date.now(), clearTimeout);
      await this.persist();
      return { status: 200, body: { ok: true } };
    }

    async fetch(request) {
      const url = new URL(request.url);
      if (request.method !== "POST") return jsonResponse({ ok: false }, 404);
      if (url.pathname === "/acquire") {
        const result = await this.acquire();
        const headers = { "Content-Type": "application/json; charset=utf-8", "Cache-Control": "no-store" };
        if (result.retryAfter) headers["Retry-After"] = String(result.retryAfter);
        return new Response(JSON.stringify(result.body), { status: result.status, headers });
      }
      if (url.pathname === "/release") {
        const result = await this.release();
        return jsonResponse(result.body, result.status);
      }
      if (url.pathname === "/state") {
        await this.ensureLoaded();
        return jsonResponse({ ...this.core.snapshot(Date.now()), budget: this.budget });
      }
      return jsonResponse({ ok: false }, 404);
    }
  };
}

export const IgdbGate = createDurableGateClass("IGDB_GATE", IGDB_GATE_DEFAULTS);
export const SgdbGate = createDurableGateClass("SGDB_GATE", SGDB_GATE_DEFAULTS);
