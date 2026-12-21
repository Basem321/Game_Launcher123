import { test } from "node:test";
import assert from "node:assert/strict";
import { GateCore, IgdbGate, TokenBucket } from "../src/gate.js";

test("token bucket refills at the configured rate", () => {
  const bucket = new TokenBucket(3, 3, 0);
  assert.equal(bucket.take(0), true);
  assert.equal(bucket.take(0), true);
  assert.equal(bucket.take(0), true);
  assert.equal(bucket.take(0), false);
  assert.ok(bucket.msUntilToken(0) > 0 && bucket.msUntilToken(0) <= 334);
  assert.equal(bucket.take(334), true);
});

test("gate enforces concurrency, queue limit and queue timeout", async () => {
  const core = new GateCore({
    ratePerSec: 100,
    capacity: 10,
    maxConcurrent: 1,
    queueLimit: 1,
    queueTimeoutMs: 25,
    nowMs: 0,
  });
  assert.equal(core.startNow(0), true);
  const timeout = new Promise((resolve, reject) =>
    core.enqueue(0, resolve, reject, setTimeout, clearTimeout),
  );
  await assert.rejects(timeout, (error) => error.reason === "queue_timeout");

  const full = new GateCore({
    ratePerSec: 100,
    capacity: 10,
    maxConcurrent: 1,
    queueLimit: 1,
    queueTimeoutMs: 5000,
    nowMs: 0,
  });
  assert.equal(full.startNow(0), true);
  let released = false;
  const queued = new Promise((resolve, reject) =>
    full.enqueue(0, resolve, reject, setTimeout, clearTimeout),
  );
  const fullPromise = new Promise((resolve, reject) =>
    full.enqueue(0, resolve, reject, setTimeout, clearTimeout),
  );
  await assert.rejects(fullPromise, (error) => error.reason === "queue_full");
  full.release(0, clearTimeout);
  await queued;
  released = true;
  assert.equal(released, true);
  assert.equal(full.inFlight, 1);
  full.release(0, clearTimeout);
  assert.equal(full.inFlight, 0);
});

test("durable gate enforces the daily upstream budget and reports state", async () => {
  const storage = new Map();
  const state = {
    storage: {
      async get(key) {
        return storage.get(key);
      },
      async put(key, value) {
        storage.set(key, value);
      },
    },
  };
  const env = {
    IGDB_GATE_DAILY_BUDGET: "1",
    IGDB_GATE_RATE_PER_SEC: "100",
    IGDB_GATE_CAPACITY: "100",
    IGDB_GATE_MAX_CONCURRENT: "2",
  };
  const gate = new IgdbGate(state, env);
  const first = await gate.fetch(new Request("https://gate/acquire", { method: "POST" }));
  assert.equal(first.status, 200);
  const second = await gate.fetch(new Request("https://gate/acquire", { method: "POST" }));
  assert.equal(second.status, 503);
  assert.equal((await second.json()).reason, "budget_exhausted");
  assert.equal(second.headers.get("Retry-After"), "3600");
  const release = await gate.fetch(new Request("https://gate/release", { method: "POST" }));
  assert.equal(release.status, 200);
  const snapshot = await gate.fetch(new Request("https://gate/state", { method: "POST" }));
  const body = await snapshot.json();
  assert.equal(body.budget.count, 1);
  assert.equal(body.inFlight, 0);
});
