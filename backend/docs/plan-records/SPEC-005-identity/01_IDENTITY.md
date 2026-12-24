---
model: sonnet
effort: medium
reason: Exact Node harness, Worker module and D1 migration provided
---

# Member identity and session issuance

Read 00_OVERVIEW.md first. Execute only this task. Run each shell block from backend in order. Use Node 24. No external credentials or remote calls.

## Harness

```sh
set -eu
mkdir -p client/members
cat > client/members/biome.json <<'CONFIG'
{
	"linter": { "enabled": true, "rules": { "recommended": true } },
	"formatter": { "enabled": true }
}
CONFIG
node --input-type=module <<'SETUP'
import { readFileSync, writeFileSync } from "node:fs";
const file = "client/package.json";
const pkg = JSON.parse(readFileSync(file, "utf8"));
pkg.scripts["test:members"] = "node --test members/*.test.mjs";
pkg.scripts["check:members"] = "cd members && npm exec --yes --package=@biomejs/biome@2.4.8 -- biome check .";
writeFileSync(file, JSON.stringify(pkg, null, 2) + "\n");
SETUP
cat >client/members/identity.test.mjs <<'HARNESS'
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { current, identity } from "./identity.mjs";

const origin = "https://customer.example";
const session = "__Host-mmk-session";
const flow = "__Host-mmk-flow";
const pair = await crypto.subtle.generateKey(
  { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, hash: "SHA-256", publicExponent: new Uint8Array([1, 0, 1]) },
  true, ["sign", "verify"],
);
const jwk = { ...await crypto.subtle.exportKey("jwk", pair.publicKey), kid: "fixture", use: "sig" };
const b64 = (x) => Buffer.from(x).toString("base64url");

async function signed(claims, bad) {
  const data = [ { alg: "RS256", kid: "fixture" }, claims ].map((v) => b64(JSON.stringify(v))).join(".");
  const sig = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", pair.privateKey, Buffer.from(data));
  return data + "." + (bad ? "YWJj" : b64(sig));
}

function setup(t) {
  const db = new DatabaseSync(":memory:");
  t.after(() => db.close());
  db.exec(readFileSync(new URL("../../migrations/0007_member_identity.sql", import.meta.url), "utf8"));
  const env = {
    MEMBER_ORIGIN: origin,
    LINE_CHANNEL_ID: "123",
    GOOGLE_CLIENT_ID: "g",
    LINE_CHANNEL_SECRET: crypto.randomUUID(),
    GOOGLE_CLIENT_SECRET: crypto.randomUUID(),
    DB: {
      prepare(sql) {
        const stmt = db.prepare(sql);
        return { bind: (...args) => ({
          first: async () => stmt.get(...args) ?? null,
          run: () => ({ results: stmt.all(...args) }),
        }) };
      },
      batch(stmts) {
        db.exec("BEGIN");
        try {
          const rows = stmts.map((s) => s.run());
          db.exec("COMMIT");
          return rows;
        } catch (error) {
          db.exec("ROLLBACK");
          throw error;
        }
      },
    },
  };
  const req = (path, cookie = "", src = origin) => new Request(origin + "/v1/member" + path, {
    method: /^\/(login|logout)/.test(path) ? "POST" : "GET",
    headers: { cookie, origin: src },
  });
  const call = (path, cookie, src) => identity(req(path, cookie, src), env, path.split("?")[0]);
  const who = (cookie) => current(req("/session", cookie), env);
  const opts = { claims: {}, requests: [] };
  let params;
  t.mock.method(globalThis, "fetch", async (url, init) => {
    opts.requests.push({ url, init });
    const now = Math.floor(Date.now() / 1000);
    const google = params.get("client_id") === "g";
    const claims = { iss: google ? "https://accounts.google.com" : "https://access.line.me",
      aud: params.get("client_id"), exp: now + 900, iat: now, sub: "same", name: "คุณเอ",
      nonce: params.get("nonce"), ...opts.claims };
    if (url === "https://www.googleapis.com/oauth2/v3/certs") return Response.json({ keys: [jwk] });
    if (url === "https://api.line.me/oauth2/v2.1/verify") return Response.json(claims, { status: opts.deny ? 400 : 200 });
    if (url === (google ? "https://oauth2.googleapis.com/token" : "https://api.line.me/oauth2/v2.1/token")) {
      return Response.json({ id_token: google ? await signed(claims, opts.bad) : "line-id" });
    }
    throw new Error("unknown provider URL");
  });
  async function start(provider, old) {
    const res = await call("/login/" + provider, old);
    assert.equal(res.status, 303);
    const url = new URL(res.headers.get("location"));
    params = url.searchParams;
    assert.equal(url.origin + url.pathname, provider === "google" ? "https://accounts.google.com/o/oauth2/v2/auth" : "https://access.line.me/oauth2/v2.1/authorize");
    assert.equal(params.get("scope"), "openid profile");
    assert.equal(params.get("code_challenge_method"), "S256");
    assert.equal(params.get("redirect_uri"), origin + "/v1/member/callback/" + provider);
    const cookie = [pick(res, flow), old].filter(Boolean).join("; ");
    return { params, cookie, path: "/callback/" + provider + "?state=" + params.get("state") + "&code=xyz" };
  }
  async function login(provider, old) {
    const f = await start(provider, old);
    const res = await call(f.path, f.cookie);
    assert.equal(res.headers.get("location"), origin + "/account/");
    return pick(res, session);
  }
  return { db, env, opts, call, who, start, login };
}

function pick(res, name) {
  const raw = res.headers.getSetCookie().find((v) => v.startsWith(name + "="));
  assert.ok(raw);
  for (const flag of ["HttpOnly", "Secure", "SameSite=Lax", "Path=/", "Max-Age=" + (name === session ? 604800 : 300)]) assert.ok(raw.split("; ").includes(flag));
  assert.doesNotMatch(raw, /domain=/i);
  return raw.split(";")[0];
}

function failed(res) {
  assert.equal(res.headers.get("location"), origin + "/account/?login=failed");
  assert.ok(!res.headers.getSetCookie().some((v) => v.startsWith(session + "=")));
}

HARNESS
```

## Tests

```sh
set -eu
cat >>client/members/identity.test.mjs <<'TESTS'
test("guest, missing credentials and wrong origin", async (t) => {
  const { env, call } = setup(t);
  assert.equal((await call("/login/google", "", "https://other.example")).status, 403);
  delete env.GOOGLE_CLIENT_SECRET;
  delete env.LINE_CHANNEL_ID;
  assert.deepEqual(await (await call("/session")).json(), { providers: [], member: null });
  assert.equal((await call("/login/google")).status, 503);
});

test("provider binding, single use, PKCE, rotation and logout", async (t) => {
  const { db, start, call, login, who, opts } = setup(t);
  const f = await start("line");
  failed(await call(f.path));
  failed(await call(f.path.replace("line", "google"), f.cookie));
  failed(await call(f.path + "&state=other", f.cookie));
  assert.equal(opts.requests.length, 0);
  const responses = await Promise.all([call(f.path, f.cookie), call(f.path, f.cookie)]);
  const ok = responses.filter((r) => r.headers.get("location") === origin + "/account/");
  assert.equal(ok.length, 1);
  const first = pick(ok[0], session);
  assert.equal(opts.requests.length, 2);
  const [exchange, verify] = opts.requests;
  assert.equal(exchange.init.redirect, "error");
  const body = new URLSearchParams(exchange.init.body);
  assert.equal(body.get("redirect_uri"), f.params.get("redirect_uri"));
  assert.equal(body.get("code"), "xyz");
  assert.equal(b64(await crypto.subtle.digest("SHA-256", Buffer.from(body.get("code_verifier")))), f.params.get("code_challenge"));
  const line = new URLSearchParams(verify.init.body);
  assert.equal(line.get("nonce"), f.params.get("nonce"));
  assert.equal(line.get("id_token"), "line-id");
  const person = await who(first);
  assert.deepEqual(person, { id: person.id, provider: "line", display_name: "คุณเอ" });
  assert.ok(!JSON.stringify(db.prepare("SELECT * FROM member_sessions").all()).includes(first.split("=")[1]));
  const second = await login("google", first);
  assert.equal(await who(first), null);
  assert.notEqual(person.id, (await who(second)).id);
  assert.deepEqual(await who(await login("line")), person);
  assert.equal((await call("/logout", second, "https://other.example")).status, 403);
  assert.ok(await who(second));
  const out = await call("/logout", second);
  assert.equal(out.status, 204);
  assert.match(out.headers.get("set-cookie"), /__Host-mmk-session=; Max-Age=0/);
  assert.equal(await who(second), null);
});

test("cancelled and expired flows cannot be redeemed", async (t) => {
  const { db, start, call, opts } = setup(t);
  const f = await start("line");
  failed(await call(f.path + "&error=cancelled", f.cookie));
  failed(await call(f.path, f.cookie));
  const g = await start("line");
  db.exec("UPDATE member_flows SET expires_at=unixepoch()");
  failed(await call(g.path, g.cookie));
  assert.equal(opts.requests.length, 0);
  assert.equal(db.prepare("SELECT count(*) AS n FROM members").get().n, 0);
});

test("invalid claims, forged signature and denied LINE verification", async (t) => {
  const { db, start, call, opts } = setup(t);
  for (const claims of [{ iss: "wrong" }, { sub: "" }, { aud: "x" }, { exp: 0 }, { nonce: "wrong" }, { azp: "x" }, {}]) {
    opts.claims = claims;
    opts.bad = !Object.keys(claims).length;
    const g = await start("google");
    failed(await call(g.path, g.cookie));
  }
  opts.deny = true;
  const l = await start("line");
  failed(await call(l.path, l.cookie));
  assert.equal(db.prepare("SELECT count(*) AS n FROM members").get().n, 0);
});

test("D1 expiry and revoked identity block access and reissue", async (t) => {
  const { db, start, call, login, who } = setup(t);
  const a = await login("google");
  db.exec("UPDATE member_sessions SET expires_at=unixepoch()");
  assert.equal(await who(a), null);
  const b = await login("google");
  db.exec("UPDATE members SET revoked_at=unixepoch()");
  assert.equal(await who(b), null);
  const f = await start("google");
  failed(await call(f.path, f.cookie));
  assert.equal(db.prepare("SELECT count(*) AS n FROM member_sessions").get().n, 1);
});
TESTS
```

## Red

Expect ERR_MODULE_NOT_FOUND for identity.mjs before implementation.

```sh
set -eu
if output=$(node --test client/members/identity.test.mjs 2>&1); then exit 1; fi
printf '%s\n' "$output" | grep ERR_MODULE_NOT_FOUND
```

## Implementation

```sh
set -eu
cat >migrations/0007_member_identity.sql <<'SQL'
CREATE TABLE IF NOT EXISTS members (
  id TEXT PRIMARY KEY NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('line','google')),
  subject TEXT NOT NULL,
  display_name TEXT NOT NULL,
  revoked_at INTEGER,
  UNIQUE(provider, subject)
);
CREATE TABLE IF NOT EXISTS member_sessions (
  digest TEXT PRIMARY KEY NOT NULL,
  member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS member_session_expiry ON member_sessions(expires_at);
CREATE INDEX IF NOT EXISTS member_session_owner ON member_sessions(member_id);
CREATE TABLE IF NOT EXISTS member_flows (
  browser_digest TEXT PRIMARY KEY NOT NULL,
  state_digest TEXT NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('line','google')),
  nonce TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS member_flow_expiry ON member_flows(expires_at);
SQL
cat >client/members/identity.mjs <<'MODULE'
const SESSION = "__Host-mmk-session";
const FLOW = "__Host-mmk-flow";
const encoder = new TextEncoder();

function settings(env) {
  const configs = {
    line: {
      id: env.LINE_CHANNEL_ID,
      secret: env.LINE_CHANNEL_SECRET,
      issuer: "https://access.line.me",
      authorize: "https://access.line.me/oauth2/v2.1/authorize",
      token: "https://api.line.me/oauth2/v2.1/token",
    },
    google: {
      id: env.GOOGLE_CLIENT_ID,
      secret: env.GOOGLE_CLIENT_SECRET,
      issuer: "https://accounts.google.com",
      authorize: "https://accounts.google.com/o/oauth2/v2/auth",
      token: "https://oauth2.googleapis.com/token",
    },
  };
  const available = new Map();
  if (!URL.canParse(env.MEMBER_ORIGIN)) return available;
  const url = new URL(env.MEMBER_ORIGIN);
  if (url.protocol !== "https:" || url.origin !== env.MEMBER_ORIGIN) return available;
  for (const [provider, config] of Object.entries(configs)) {
    if (config.id?.trim() && config.secret?.trim()) {
      available.set(provider, { ...config, provider, callback: url.origin + "/v1/member/callback/" + provider });
    }
  }
  return available;
}

function random() {
  return Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) => b.toString(16).padStart(2, "0")).join("");
}

async function digest(value) {
  const bytes = new Uint8Array(await crypto.subtle.digest("SHA-256", encoder.encode(value)));
  return btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

function read(request, name) {
  const matches = (request.headers.get("Cookie") ?? "").split(";").map((v) => v.trim()).filter((v) => v.startsWith(name + "="));
  if (matches.length !== 1) return "";
  const value = matches[0].slice(name.length + 1);
  return /^[a-f0-9]{64}$/.test(value) ? value : "";
}

function cookie(name, value = "", age = 0) {
  return name + "=" + value + "; Max-Age=" + age + "; Path=/; HttpOnly; Secure; SameSite=Lax";
}

function reply(status, location, ...cookies) {
  const headers = new Headers({ "Cache-Control": "no-store", "Referrer-Policy": "no-referrer" });
  if (location) headers.set("Location", location);
  for (const value of cookies) headers.append("Set-Cookie", value);
  return new Response(null, { status, headers });
}

export async function sessionDigest(request) {
  const token = read(request, SESSION);
  return token ? digest(token) : "";
}

export async function current(request, env) {
  const raw = read(request, SESSION);
  if (!raw) return null;
  const row = await env.DB.prepare(`SELECT m.id, m.provider, m.display_name
    FROM member_sessions s JOIN members m ON m.id=s.member_id
    WHERE s.digest=? AND s.expires_at>unixepoch() AND m.revoked_at IS NULL`)
    .bind(await digest(raw)).first();
  return row ? { id: row.id, provider: row.provider, display_name: row.display_name } : null;
}

async function begin(request, env, config) {
  const browser = random();
  const state = random();
  const nonce = random();
  const verifier = await digest("pkce:" + browser);
  const db = env.DB;
  await db.batch([
    db.prepare("DELETE FROM member_flows WHERE browser_digest=?").bind(await digest(read(request, FLOW))),
    db.prepare("DELETE FROM member_flows WHERE browser_digest IN (SELECT browser_digest FROM member_flows WHERE expires_at<=unixepoch() ORDER BY expires_at LIMIT ?)").bind(32),
    db.prepare("DELETE FROM member_sessions WHERE digest IN (SELECT digest FROM member_sessions WHERE expires_at<=unixepoch() ORDER BY expires_at LIMIT ?)").bind(32),
    db.prepare("INSERT INTO member_flows(browser_digest,state_digest,provider,nonce,expires_at) VALUES(?,?,?,?,unixepoch()+300)")
      .bind(await digest(browser), await digest(state), config.provider, nonce),
  ]);
  const query = new URLSearchParams({
    response_type: "code",
    client_id: config.id,
    redirect_uri: config.callback,
    scope: "openid profile",
    state, nonce,
    code_challenge_method: "S256",
    code_challenge: await digest(verifier),
  });
  return reply(303, config.authorize + "?" + query, cookie(FLOW, browser, 300));
}

function check(valid) {
  if (!valid) throw new Error("Login failed");
}

async function providerJson(url, fields) {
  const res = await fetch(url, {
    redirect: "error",
    signal: AbortSignal.timeout(8000),
    ...(fields && {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: new URLSearchParams(fields).toString(),
    }),
  });
  check(res.status === 200);
  const reader = res.body.getReader();
  const decoder = new TextDecoder("utf-8", { fatal: true });
  let text = "";
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return JSON.parse(text + decoder.decode());
    size += value.byteLength;
    if (size > 65536) {
      await reader.cancel();
      throw new Error("Oversized provider response");
    }
    text += decoder.decode(value, { stream: true });
  }
}

function decode(segment) {
  check(/^[A-Za-z0-9_-]+$/.test(segment));
  return Uint8Array.from(atob(segment.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));
}

function parse(segment) {
  return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(decode(segment)));
}

async function verifyGoogle(token) {
  const parts = token.split(".");
  check(parts.length === 3);
  const [header, payload, signature] = parts;
  const { alg, kid, crit } = parse(header);
  check(alg === "RS256" && typeof kid === "string" && kid.length && crit === undefined);
  const { keys } = await providerJson("https://www.googleapis.com/oauth2/v3/certs");
  const key = keys.find((v) => v.kid === kid && v.kty === "RSA" && v.use === "sig" && v.alg === "RS256");
  check(key);
  const algorithm = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" };
  const publicKey = await crypto.subtle.importKey("jwk", key, algorithm, false, ["verify"]);
  check(await crypto.subtle.verify(algorithm, publicKey, decode(signature), encoder.encode(header + "." + payload)));
  return parse(payload);
}

async function authenticate(config, nonce, code, browser) {
  const { id_token } = await providerJson(config.token, {
    grant_type: "authorization_code",
    client_id: config.id,
    client_secret: config.secret,
    redirect_uri: config.callback,
    code,
    code_verifier: await digest("pkce:" + browser),
  });
  check(typeof id_token === "string" && id_token.length > 0);
  const claims = config.provider === "google"
    ? await verifyGoogle(id_token)
    : await providerJson("https://api.line.me/oauth2/v2.1/verify", { id_token, client_id: config.id, nonce });
  const now = Math.floor(Date.now() / 1000);
  check(claims.iss === config.issuer && claims.aud === config.id && claims.nonce === nonce);
  check(claims.azp === undefined || claims.azp === config.id);
  check(Number.isSafeInteger(claims.exp) && claims.exp > now);
  check(Number.isSafeInteger(claims.iat) && claims.iat <= now + 60 && claims.iat < claims.exp);
  check(claims.nbf === undefined || (Number.isSafeInteger(claims.nbf) && claims.nbf <= now));
  check(typeof claims.sub === "string" && /^[!-~]{1,255}$/.test(claims.sub));
  const name = typeof claims.name === "string" ? Array.from(claims.name.trim()).slice(0, 128).join("") : "";
  return { subject: claims.sub, display: name || (config.provider === "google" ? "Google" : "LINE") };
}

async function finish(request, env, config) {
  const target = env.MEMBER_ORIGIN + "/account/";
  const db = env.DB;
  const browser = read(request, FLOW);
  const params = new URL(request.url).searchParams;
  const state = params.get("state");
  const fail = () => reply(303, target + "?login=failed");
  if (!browser || params.getAll("state").length !== 1 || !/^[a-f0-9]{64}$/.test(state)) return fail();
  const flow = await db.prepare(`DELETE FROM member_flows
    WHERE browser_digest=? AND state_digest=? AND provider=? AND expires_at>unixepoch() RETURNING nonce`)
    .bind(await digest(browser), await digest(state), config.provider).first();
  if (!flow) return fail();
  const code = params.get("code");
  if (params.has("error") || params.getAll("code").length !== 1 || !code || code.length > 4096) return fail();
  if (params.has("iss") && (params.getAll("iss").length !== 1 || params.get("iss") !== config.issuer)) return fail();
  let verified;
  try {
    verified = await authenticate(config, flow.nonce, code, browser);
  } catch {
    return fail();
  }
  const token = random();
  const hash = await digest(token);
  const old = await digest(read(request, SESSION));
  const [, inserted] = await db.batch([
    db.prepare(`INSERT INTO members(id,provider,subject,display_name) VALUES(?,?,?,?)
       ON CONFLICT(provider,subject) DO UPDATE SET display_name=excluded.display_name WHERE members.revoked_at IS NULL`)
      .bind(crypto.randomUUID(), config.provider, verified.subject, verified.display),
    db.prepare(`INSERT INTO member_sessions(digest,member_id,expires_at)
       SELECT ?,id,unixepoch()+604800 FROM members WHERE provider=? AND subject=? AND revoked_at IS NULL RETURNING member_id`)
      .bind(hash, config.provider, verified.subject),
    db.prepare("DELETE FROM member_sessions WHERE digest=? AND EXISTS(SELECT 1 FROM member_sessions WHERE digest=?)").bind(old, hash),
  ]);
  if (!inserted.results.length) return fail();
  return reply(303, target, cookie(FLOW), cookie(SESSION, token, 604800));
}

export async function identity(request, env, path) {
  const available = settings(env);
  if (request.method === "GET" && path === "/session") {
    return Response.json({ providers: [...available.keys()], member: await current(request, env) },
      { headers: { "Cache-Control": "no-store" } });
  }
  if (request.method === "POST" && (!env.MEMBER_ORIGIN || request.headers.get("Origin") !== env.MEMBER_ORIGIN)) return reply(403);
  if (path === "/logout" && request.method === "POST") {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM member_sessions WHERE digest=?").bind(await digest(read(request, SESSION))),
      env.DB.prepare("DELETE FROM member_flows WHERE browser_digest=?").bind(await digest(read(request, FLOW))),
    ]);
    return reply(204, null, cookie(SESSION), cookie(FLOW));
  }
  const match = /^\/(login|callback)\/(line|google)$/.exec(path);
  if (!match) return reply(404);
  const config = available.get(match[2]);
  if (!config) return reply(503);
  if (match[1] === "login" && request.method === "POST") return begin(request, env, config);
  if (match[1] === "callback" && request.method === "GET") return finish(request, env, config);
  return reply(405);
}
MODULE
```

## Green and standards

Expect five passes and both syntax checks to exit zero.

```sh
set -eu
node --test client/members/identity.test.mjs
node --check client/members/identity.mjs
node --check client/members/identity.test.mjs
npm --prefix client run check:members -- --write
npm --prefix client run check:members
npm --prefix client run test:members
```
