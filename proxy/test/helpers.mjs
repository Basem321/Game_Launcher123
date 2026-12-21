export function fakeD1() {
  const rows = new Map();
  return {
    rows,
    prepare(sql) {
      const statement = {
        params: [],
        bind(...args) {
          statement.params = args;
          return statement;
        },
        async first() {
          if (!/SELECT/i.test(sql)) throw new Error("unsupported fake D1 query");
          const key = statement.params[0];
          const row = rows.get(key);
          return row ? { ...row } : null;
        },
        async run() {
          if (!/INSERT/i.test(sql)) throw new Error("unsupported fake D1 write");
          const [key, kind, body, fetchedAt, expiresAt] = statement.params;
          rows.set(key, { key, kind, body, fetched_at: fetchedAt, expires_at: expiresAt });
          return { success: true };
        },
      };
      return statement;
    },
  };
}

export function fakeCache() {
  const map = new Map();
  return {
    map,
    async match(request) {
      const key = typeof request === "string" ? request : request.url;
      const body = map.get(key);
      return body === undefined ? undefined : new Response(body, { status: 200 });
    },
    async put(request, response) {
      const key = typeof request === "string" ? request : request.url;
      map.set(key, await response.text());
    },
  };
}

export function fakeKv() {
  const map = new Map();
  let writes = 0;
  return {
    map,
    get writes() {
      return writes;
    },
    async get(key) {
      return map.has(key) ? map.get(key) : null;
    },
    async put(key, value) {
      writes += 1;
      map.set(key, value);
    },
    async delete(key) {
      map.delete(key);
    },
  };
}

export function fakeGate(options = {}) {
  let acquires = 0;
  let releases = 0;
  return {
    get acquires() {
      return acquires;
    },
    get releases() {
      return releases;
    },
    idFromName() {
      return "global";
    },
    get() {
      return {
        async fetch(url) {
          if (String(url).endsWith("/acquire")) acquires += 1;
          if (String(url).endsWith("/release")) releases += 1;
          if (options.fail) {
            const headers = { "Content-Type": "application/json" };
            if (options.fail.retryAfter) headers["Retry-After"] = String(options.fail.retryAfter);
            return new Response(JSON.stringify({ ok: false, reason: options.fail.reason || "busy" }), {
              status: 503,
              headers,
            });
          }
          return new Response(JSON.stringify({ ok: true }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          });
        },
      };
    },
  };
}

export function fakeFetch(handler) {
  const calls = [];
  const fetchImpl = async (url, init = {}) => {
    const entry = { url: String(url), init, body: typeof init.body === "string" ? init.body : "" };
    calls.push(entry);
    const reply = await handler(entry, calls.length - 1);
    if (reply instanceof Response) return reply;
    const status = reply.status || 200;
    const headers = { "Content-Type": "application/json", ...(reply.headers || {}) };
    const body = typeof reply.body === "string" ? reply.body : JSON.stringify(reply.body ?? {});
    return new Response(body, { status, headers });
  };
  return { fetchImpl, calls };
}

export function makeEnv(overrides = {}) {
  return {
    TWITCH_CLIENT_ID: "fake-client-id",
    TWITCH_CLIENT_SECRET: "fake-client-secret-value",
    STEAMGRIDDB_API_KEY: "fake-sgdb-secret-value",
    DB: fakeD1(),
    TOKEN_KV: fakeKv(),
    __cache: fakeCache(),
    IGDB_GATE: fakeGate(),
    SGDB_GATE: fakeGate(),
    ...overrides,
  };
}

export function makeCtx() {
  const pending = [];
  return {
    pending,
    waitUntil(promise) {
      pending.push(promise);
    },
  };
}

export function get(path, headers = {}) {
  return new Request(`https://media.example${path}`, {
    method: "GET",
    headers: { "CF-Connecting-IP": "203.0.113.10", ...headers },
  });
}
