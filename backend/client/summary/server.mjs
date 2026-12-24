// Synthetic API for the local customer build. Never listen on a public interface.

import { randomUUID } from "node:crypto";
import { createServer } from "node:http";
import { createPilot } from "./pilot.mjs";

const origin = "http://127.0.0.1:3156";
const api = createPilot();
let minute = 0,
	count = 0;
const server = createServer(async (req, res) => {
	res.setHeader("Cache-Control", "private, no-store");
	res.setHeader("X-Content-Type-Options", "nosniff");
	res.setHeader("Referrer-Policy", "no-referrer");
	function send(status, data) {
		res.writeHead(status, { "Content-Type": "application/json" });
		res.end(data === undefined ? undefined : JSON.stringify(data));
	}
	const fail = (status) =>
		send(status, {
			request_id: randomUUID(),
			code: "UNAVAILABLE",
			message: "Unavailable",
		});
	if (req.headers.host !== "127.0.0.1:3157" || req.headers.origin !== origin)
		return fail(403);
	res.setHeader("Access-Control-Allow-Origin", origin);
	res.setHeader(
		"Access-Control-Allow-Headers",
		"Authorization, Content-Type, CF-Turnstile-Response",
	);
	res.setHeader("Access-Control-Allow-Methods", "GET, POST, DELETE");
	if (req.method === "OPTIONS") return send(204);
	if (minute !== Math.floor(Date.now() / 60000)) {
		minute = Math.floor(Date.now() / 60000);
		count = 0;
	}
	if (++count > 90) return fail(429);
	try {
		const path = req.url;
		const chunks = [];
		let bytes = 0;
		for await (const chunk of req) {
			bytes += chunk.length;
			if (bytes > 4096) return fail(413);
			chunks.push(chunk);
		}
		if (
			bytes &&
			!/^application\/json\b/i.test(req.headers["content-type"] ?? "")
		)
			return fail(400);
		const body = bytes ? JSON.parse(Buffer.concat(chunks).toString()) : {};
		const token =
			/^Bearer ([\w-]{43})$/.exec(req.headers.authorization ?? "")?.[1] ?? "";
		if (req.method === "GET" && path === "/v1/reading-options")
			return send(200, api.options);
		if (req.method === "POST" && path === "/v1/readings/intake") {
			if (body.suggestion_id || Object.keys(body).length !== 1)
				return fail(400);
			return send(200, api.screen(body.question_text));
		}
		if (req.method === "POST" && path === "/v1/readings") {
			const r = api.draw(token, body);
			return r ? send(201, r) : fail(404);
		}
		const match =
			/^\/v1\/readings\/([\w-]{22})(?:\/(expansion|summary))?$/.exec(path);
		if (!match) return fail(404);
		const [, id, action] = match;
		if (!api.get(id, token)) return fail(404);
		if (req.method === "POST" && action === "summary") {
			const result = await api.summary(id, token, body);
			return send(
				result.status,
				result.status === 204 ? undefined : await result.json(),
			);
		}
		if (req.method === "POST" && action === "expansion")
			return send(200, api.expand(id, token));
		if (!action && req.method === "GET") return send(200, api.get(id, token));
		if (!action && req.method === "DELETE" && api.remove(id, token))
			return send(204);
		return fail(404);
	} catch {
		return fail(400);
	}
});
server.listen(3157, "127.0.0.1");
