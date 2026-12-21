import { history } from "./history.mjs";
import { current, identity } from "./identity.mjs";

function fail(status) {
	return new Response(null, { status });
}

async function handle(req, env) {
	const url = new URL(req.url);
	const origin = env.MEMBER_ORIGIN;
	if (
		!origin ||
		url.origin !== origin ||
		(req.headers.get("sec-fetch-site") === "cross-site" &&
			!url.pathname.startsWith("/v1/member/callback/"))
	)
		return fail(403);
	if (req.method !== "GET" && req.headers.get("origin") !== origin)
		return fail(403);
	if (!url.pathname.startsWith("/v1/member/") || url.search.length > 8192)
		return fail(404);
	const path = url.pathname.slice("/v1/member".length);
	const key = req.headers.get("CF-Connecting-IP") || "unknown";
	const { success } = await env.PUBLIC_RATE_LIMITER.limit({
		key: "members:" + key,
	});
	if (!success) return fail(429);
	const login = /^\/login\/(line|google)$/.test(path);
	const callback = /^\/callback\/(line|google)$/.test(path);
	const item = /^\/history\/[A-Za-z0-9_-]{22}$/.test(path);
	const privatePath = item || path === "/history";
	const permitted =
		(req.method === "GET" &&
			(callback || path === "/session" || privatePath)) ||
		(req.method === "POST" && (login || path === "/logout" || item)) ||
		(req.method === "DELETE" && item);
	if (!permitted) return fail(404);
	if (req.body) {
		const reader = req.body.getReader();
		let size = 0;
		const chunks = [];
		for (;;) {
			const { done, value } = await reader.read();
			if (done) break;
			size += value.byteLength;
			if (size > 1024) {
				void reader.cancel();
				return fail(413);
			}
			chunks.push(value);
		}
		req = new Request(req.url, {
			method: req.method,
			headers: req.headers,
			body: new Blob(chunks),
		});
	}
	if (!privatePath) return identity(req, env, path);
	const member = await current(req, env);
	if (!member) return fail(401);
	return history(req, env, path, member);
}

export async function route(request, env) {
	let response;
	try {
		response = await handle(request, env);
	} catch {
		response = fail(503);
	}
	const requestId = crypto.randomUUID();
	const out =
		response.status >= 400
			? Response.json(
					{
						request_id: requestId,
						code: "MEMBER_REQUEST_FAILED",
						message: "Member request failed",
					},
					{ status: response.status },
				)
			: new Response(response.body, response);
	out.headers.set("Cache-Control", "private, no-store");
	out.headers.set("Referrer-Policy", "no-referrer");
	out.headers.set("X-Content-Type-Options", "nosniff");
	out.headers.set(
		"Content-Security-Policy",
		"default-src 'none'; frame-ancestors 'none'",
	);
	if (
		out.status >= 400 ||
		request.method !== "GET" ||
		new URL(request.url).pathname.includes("/callback/")
	) {
		const cancelled = out.headers
			.get("location")
			?.endsWith("/account/?login=failed");
		console.info(
			"member",
			requestId,
			request.method,
			out.status,
			cancelled ? "login_failed" : "",
		);
	}
	return out;
}
