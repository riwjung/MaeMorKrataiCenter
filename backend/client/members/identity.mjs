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
	if (url.protocol !== "https:" || url.origin !== env.MEMBER_ORIGIN)
		return available;
	for (const [provider, config] of Object.entries(configs)) {
		if (config.id?.trim() && config.secret?.trim()) {
			available.set(provider, {
				...config,
				provider,
				callback: url.origin + "/v1/member/callback/" + provider,
			});
		}
	}
	return available;
}

function random() {
	return Array.from(crypto.getRandomValues(new Uint8Array(32)), (b) =>
		b.toString(16).padStart(2, "0"),
	).join("");
}

async function digest(value) {
	const bytes = new Uint8Array(
		await crypto.subtle.digest("SHA-256", encoder.encode(value)),
	);
	return btoa(String.fromCharCode(...bytes))
		.replaceAll("+", "-")
		.replaceAll("/", "_")
		.replaceAll("=", "");
}

function read(request, name) {
	const matches = (request.headers.get("Cookie") ?? "")
		.split(";")
		.map((v) => v.trim())
		.filter((v) => v.startsWith(name + "="));
	if (matches.length !== 1) return "";
	const value = matches[0].slice(name.length + 1);
	return /^[a-f0-9]{64}$/.test(value) ? value : "";
}

function cookie(name, value = "", age = 0) {
	return (
		name +
		"=" +
		value +
		"; Max-Age=" +
		age +
		"; Path=/; HttpOnly; Secure; SameSite=Lax"
	);
}

function reply(status, location, ...cookies) {
	const headers = new Headers({
		"Cache-Control": "no-store",
		"Referrer-Policy": "no-referrer",
	});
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
		.bind(await digest(raw))
		.first();
	return row
		? { id: row.id, provider: row.provider, display_name: row.display_name }
		: null;
}

async function begin(request, env, config) {
	const browser = random();
	const state = random();
	const nonce = random();
	const verifier = await digest("pkce:" + browser);
	const db = env.DB;
	await db.batch([
		db
			.prepare("DELETE FROM member_flows WHERE browser_digest=?")
			.bind(await digest(read(request, FLOW))),
		db
			.prepare(
				"DELETE FROM member_flows WHERE browser_digest IN (SELECT browser_digest FROM member_flows WHERE expires_at<=unixepoch() ORDER BY expires_at LIMIT ?)",
			)
			.bind(32),
		db
			.prepare(
				"DELETE FROM member_sessions WHERE digest IN (SELECT digest FROM member_sessions WHERE expires_at<=unixepoch() ORDER BY expires_at LIMIT ?)",
			)
			.bind(32),
		db
			.prepare(
				"INSERT INTO member_flows(browser_digest,state_digest,provider,nonce,expires_at) VALUES(?,?,?,?,unixepoch()+300)",
			)
			.bind(await digest(browser), await digest(state), config.provider, nonce),
	]);
	const query = new URLSearchParams({
		response_type: "code",
		client_id: config.id,
		redirect_uri: config.callback,
		scope: "openid profile",
		state,
		nonce,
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
	return Uint8Array.from(
		atob(segment.replaceAll("-", "+").replaceAll("_", "/")),
		(c) => c.charCodeAt(0),
	);
}

function parse(segment) {
	return JSON.parse(
		new TextDecoder("utf-8", { fatal: true }).decode(decode(segment)),
	);
}

async function verifyGoogle(token) {
	const parts = token.split(".");
	check(parts.length === 3);
	const [header, payload, signature] = parts;
	const { alg, kid, crit } = parse(header);
	check(
		alg === "RS256" &&
			typeof kid === "string" &&
			kid.length &&
			crit === undefined,
	);
	const { keys } = await providerJson(
		"https://www.googleapis.com/oauth2/v3/certs",
	);
	const key = keys.find(
		(v) =>
			v.kid === kid && v.kty === "RSA" && v.use === "sig" && v.alg === "RS256",
	);
	check(key);
	const algorithm = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" };
	const publicKey = await crypto.subtle.importKey(
		"jwk",
		key,
		algorithm,
		false,
		["verify"],
	);
	check(
		await crypto.subtle.verify(
			algorithm,
			publicKey,
			decode(signature),
			encoder.encode(header + "." + payload),
		),
	);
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
	const claims =
		config.provider === "google"
			? await verifyGoogle(id_token)
			: await providerJson("https://api.line.me/oauth2/v2.1/verify", {
					id_token,
					client_id: config.id,
					nonce,
				});
	const now = Math.floor(Date.now() / 1000);
	check(
		claims.iss === config.issuer &&
			claims.aud === config.id &&
			claims.nonce === nonce,
	);
	check(claims.azp === undefined || claims.azp === config.id);
	check(Number.isSafeInteger(claims.exp) && claims.exp > now);
	check(
		Number.isSafeInteger(claims.iat) &&
			claims.iat <= now + 60 &&
			claims.iat < claims.exp,
	);
	check(
		claims.nbf === undefined ||
			(Number.isSafeInteger(claims.nbf) && claims.nbf <= now),
	);
	check(typeof claims.sub === "string" && /^[!-~]{1,255}$/.test(claims.sub));
	const name =
		typeof claims.name === "string"
			? Array.from(claims.name.trim()).slice(0, 128).join("")
			: "";
	return {
		subject: claims.sub,
		display: name || (config.provider === "google" ? "Google" : "LINE"),
	};
}

async function finish(request, env, config) {
	const target = env.MEMBER_ORIGIN + "/account/";
	const db = env.DB;
	const browser = read(request, FLOW);
	const params = new URL(request.url).searchParams;
	const state = params.get("state");
	const fail = () => reply(303, target + "?login=failed");
	if (
		!browser ||
		params.getAll("state").length !== 1 ||
		!/^[a-f0-9]{64}$/.test(state)
	)
		return fail();
	const flow = await db
		.prepare(`DELETE FROM member_flows
    WHERE browser_digest=? AND state_digest=? AND provider=? AND expires_at>unixepoch() RETURNING nonce`)
		.bind(await digest(browser), await digest(state), config.provider)
		.first();
	if (!flow) return fail();
	const code = params.get("code");
	if (
		params.has("error") ||
		params.getAll("code").length !== 1 ||
		!code ||
		code.length > 4096
	)
		return fail();
	if (
		params.has("iss") &&
		(params.getAll("iss").length !== 1 || params.get("iss") !== config.issuer)
	)
		return fail();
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
		db
			.prepare(`INSERT INTO members(id,provider,subject,display_name) VALUES(?,?,?,?)
       ON CONFLICT(provider,subject) DO UPDATE SET display_name=excluded.display_name WHERE members.revoked_at IS NULL`)
			.bind(
				crypto.randomUUID(),
				config.provider,
				verified.subject,
				verified.display,
			),
		db
			.prepare(`INSERT INTO member_sessions(digest,member_id,expires_at)
       SELECT ?,id,unixepoch()+604800 FROM members WHERE provider=? AND subject=? AND revoked_at IS NULL RETURNING member_id`)
			.bind(hash, config.provider, verified.subject),
		db
			.prepare(
				"DELETE FROM member_sessions WHERE digest=? AND EXISTS(SELECT 1 FROM member_sessions WHERE digest=?)",
			)
			.bind(old, hash),
	]);
	if (!inserted.results.length) return fail();
	return reply(303, target, cookie(FLOW), cookie(SESSION, token, 604800));
}

export async function identity(request, env, path) {
	const available = settings(env);
	if (request.method === "GET" && path === "/session") {
		return Response.json(
			{ providers: [...available.keys()], member: await current(request, env) },
			{ headers: { "Cache-Control": "no-store" } },
		);
	}
	if (
		request.method === "POST" &&
		(!env.MEMBER_ORIGIN || request.headers.get("Origin") !== env.MEMBER_ORIGIN)
	)
		return reply(403);
	if (path === "/logout" && request.method === "POST") {
		await env.DB.batch([
			env.DB.prepare("DELETE FROM member_sessions WHERE digest=?").bind(
				await digest(read(request, SESSION)),
			),
			env.DB.prepare("DELETE FROM member_flows WHERE browser_digest=?").bind(
				await digest(read(request, FLOW)),
			),
		]);
		return reply(204, null, cookie(SESSION), cookie(FLOW));
	}
	const match = /^\/(login|callback)\/(line|google)$/.exec(path);
	if (!match) return reply(404);
	const config = available.get(match[2]);
	if (!config) return reply(503);
	if (match[1] === "login" && request.method === "POST")
		return begin(request, env, config);
	if (match[1] === "callback" && request.method === "GET")
		return finish(request, env, config);
	return reply(405);
}
