import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { current, identity } from "./identity.mjs";

const origin = "https://customer.example";
const session = "__Host-mmk-session";
const flow = "__Host-mmk-flow";
const pair = await crypto.subtle.generateKey(
	{
		name: "RSASSA-PKCS1-v1_5",
		modulusLength: 2048,
		hash: "SHA-256",
		publicExponent: new Uint8Array([1, 0, 1]),
	},
	true,
	["sign", "verify"],
);
const jwk = {
	...(await crypto.subtle.exportKey("jwk", pair.publicKey)),
	kid: "fixture",
	use: "sig",
};
const b64 = (x) => Buffer.from(x).toString("base64url");

async function signed(claims, bad) {
	const data = [{ alg: "RS256", kid: "fixture" }, claims]
		.map((v) => b64(JSON.stringify(v)))
		.join(".");
	const sig = await crypto.subtle.sign(
		"RSASSA-PKCS1-v1_5",
		pair.privateKey,
		Buffer.from(data),
	);
	return data + "." + (bad ? "YWJj" : b64(sig));
}

function setup(t) {
	const db = new DatabaseSync(":memory:");
	t.after(() => db.close());
	db.exec(
		readFileSync(
			new URL("../../migrations/0007_member_identity.sql", import.meta.url),
			"utf8",
		),
	);
	const env = {
		MEMBER_ORIGIN: origin,
		LINE_CHANNEL_ID: "123",
		GOOGLE_CLIENT_ID: "g",
		LINE_CHANNEL_SECRET: crypto.randomUUID(),
		GOOGLE_CLIENT_SECRET: crypto.randomUUID(),
		DB: {
			prepare(sql) {
				const stmt = db.prepare(sql);
				return {
					bind: (...args) => ({
						first: async () => stmt.get(...args) ?? null,
						run: () => ({ results: stmt.all(...args) }),
					}),
				};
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
	const req = (path, cookie = "", src = origin) =>
		new Request(origin + "/v1/member" + path, {
			method: /^\/(login|logout)/.test(path) ? "POST" : "GET",
			headers: { cookie, origin: src },
		});
	const call = (path, cookie, src) =>
		identity(req(path, cookie, src), env, path.split("?")[0]);
	const who = (cookie) => current(req("/session", cookie), env);
	const opts = { claims: {}, requests: [] };
	let params;
	t.mock.method(globalThis, "fetch", async (url, init) => {
		opts.requests.push({ url, init });
		const now = Math.floor(Date.now() / 1000);
		const google = params.get("client_id") === "g";
		const claims = {
			iss: google ? "https://accounts.google.com" : "https://access.line.me",
			aud: params.get("client_id"),
			exp: now + 900,
			iat: now,
			sub: "same",
			name: "คุณเอ",
			nonce: params.get("nonce"),
			...opts.claims,
		};
		if (url === "https://www.googleapis.com/oauth2/v3/certs")
			return Response.json({ keys: [jwk] });
		if (url === "https://api.line.me/oauth2/v2.1/verify")
			return Response.json(claims, { status: opts.deny ? 400 : 200 });
		if (
			url ===
			(google
				? "https://oauth2.googleapis.com/token"
				: "https://api.line.me/oauth2/v2.1/token")
		) {
			return Response.json({
				id_token: google ? await signed(claims, opts.bad) : "line-id",
			});
		}
		throw new Error("unknown provider URL");
	});
	async function start(provider, old) {
		const res = await call("/login/" + provider, old);
		assert.equal(res.status, 303);
		const url = new URL(res.headers.get("location"));
		params = url.searchParams;
		assert.equal(
			url.origin + url.pathname,
			provider === "google"
				? "https://accounts.google.com/o/oauth2/v2/auth"
				: "https://access.line.me/oauth2/v2.1/authorize",
		);
		assert.equal(params.get("scope"), "openid profile");
		assert.equal(params.get("code_challenge_method"), "S256");
		assert.equal(
			params.get("redirect_uri"),
			origin + "/v1/member/callback/" + provider,
		);
		const cookie = [pick(res, flow), old].filter(Boolean).join("; ");
		return {
			params,
			cookie,
			path:
				"/callback/" + provider + "?state=" + params.get("state") + "&code=xyz",
		};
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
	for (const flag of [
		"HttpOnly",
		"Secure",
		"SameSite=Lax",
		"Path=/",
		"Max-Age=" + (name === session ? 604800 : 300),
	])
		assert.ok(raw.split("; ").includes(flag));
	assert.doesNotMatch(raw, /domain=/i);
	return raw.split(";")[0];
}

function failed(res) {
	assert.equal(res.headers.get("location"), origin + "/account/?login=failed");
	assert.ok(
		!res.headers.getSetCookie().some((v) => v.startsWith(session + "=")),
	);
}

test("guest, missing credentials and wrong origin", async (t) => {
	const { env, call } = setup(t);
	assert.equal(
		(await call("/login/google", "", "https://other.example")).status,
		403,
	);
	delete env.GOOGLE_CLIENT_SECRET;
	delete env.LINE_CHANNEL_ID;
	assert.deepEqual(await (await call("/session")).json(), {
		providers: [],
		member: null,
	});
	assert.equal((await call("/login/google")).status, 503);
});

test("provider binding, single use, PKCE, rotation and logout", async (t) => {
	const { db, start, call, login, who, opts } = setup(t);
	const f = await start("line");
	failed(await call(f.path));
	failed(await call(f.path.replace("line", "google"), f.cookie));
	failed(await call(f.path + "&state=other", f.cookie));
	assert.equal(opts.requests.length, 0);
	const responses = await Promise.all([
		call(f.path, f.cookie),
		call(f.path, f.cookie),
	]);
	const ok = responses.filter(
		(r) => r.headers.get("location") === origin + "/account/",
	);
	assert.equal(ok.length, 1);
	const first = pick(ok[0], session);
	assert.equal(opts.requests.length, 2);
	const [exchange, verify] = opts.requests;
	assert.equal(exchange.init.redirect, "error");
	const body = new URLSearchParams(exchange.init.body);
	assert.equal(body.get("redirect_uri"), f.params.get("redirect_uri"));
	assert.equal(body.get("code"), "xyz");
	assert.equal(
		b64(
			await crypto.subtle.digest(
				"SHA-256",
				Buffer.from(body.get("code_verifier")),
			),
		),
		f.params.get("code_challenge"),
	);
	const line = new URLSearchParams(verify.init.body);
	assert.equal(line.get("nonce"), f.params.get("nonce"));
	assert.equal(line.get("id_token"), "line-id");
	const person = await who(first);
	assert.deepEqual(person, {
		id: person.id,
		provider: "line",
		display_name: "คุณเอ",
	});
	assert.ok(
		!JSON.stringify(db.prepare("SELECT * FROM member_sessions").all()).includes(
			first.split("=")[1],
		),
	);
	const second = await login("google", first);
	assert.equal(await who(first), null);
	assert.notEqual(person.id, (await who(second)).id);
	assert.deepEqual(await who(await login("line")), person);
	assert.equal(
		(await call("/logout", second, "https://other.example")).status,
		403,
	);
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
	for (const claims of [
		{ iss: "wrong" },
		{ sub: "" },
		{ aud: "x" },
		{ exp: 0 },
		{ nonce: "wrong" },
		{ azp: "x" },
		{},
	]) {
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
	assert.equal(
		db.prepare("SELECT count(*) AS n FROM member_sessions").get().n,
		1,
	);
});
