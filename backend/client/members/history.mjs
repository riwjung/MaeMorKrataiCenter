import { current, sessionDigest } from "./identity.mjs";

const encoder = new TextEncoder();
const positions = ["past", "present", "future"];
const headers = { "Cache-Control": "no-store" };
const status = (code) => new Response(null, { status: code, headers });
const json = (value) => Response.json(value, { headers });
const sha = async (bytes) =>
	new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
const base64 = (bytes) =>
	btoa(String.fromCharCode(...bytes))
		.replaceAll("+", "-")
		.replaceAll("/", "_")
		.replace(/=+$/, "");

function decode(text, length) {
	if (
		typeof text !== "string" ||
		text.length !== Math.ceil((length * 4) / 3) ||
		!/^[\w-]+$/.test(text)
	)
		return null;
	const bytes = Uint8Array.from(
		atob(text.replaceAll("-", "+").replaceAll("_", "/")),
		(c) => c.charCodeAt(0),
	);
	return bytes.length === length && base64(bytes) === text ? bytes : null;
}

function equalBytes(a, b) {
	if (crypto.subtle.timingSafeEqual) return crypto.subtle.timingSafeEqual(a, b);
	let diff = 0;
	for (let i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
	return diff === 0;
}

async function save(request, env, id, owner) {
	const db = env.DB;
	if (
		request.headers.get("content-type")?.split(";")[0].trim().toLowerCase() !==
		"application/json"
	)
		return status(400);
	const body = await request.json().catch(() => null);
	if (!body || body.member_id !== owner || Object.keys(body).length !== 1)
		return status(403);
	const match = /^Bearer ([\w-]{43})$/i.exec(
		request.headers.get("authorization"),
	);
	const secret = decode(match?.[1], 32);
	if (!secret) return status(404);
	const row = await db
		.prepare(
			"SELECT intake_id, verifier FROM reading_sessions WHERE reading_id=? AND expires_at>unixepoch()",
		)
		.bind(id)
		.first();
	if (!row || !decode(row.intake_id, 16)) return status(404);
	const prefix = encoder.encode(`mmk:reading-session:v1\0${row.intake_id}`);
	const derived = await sha(
		new Uint8Array([...prefix, ...(await sha(secret))]),
	);
	const expected = decode(row.verifier, 32);
	if (!expected || !equalBytes(derived, expected)) return status(404);
	// Recheck the live session in the write. A conflicting owner never updates a row.
	const linked = await db
		.prepare(`INSERT INTO member_readings (reading_id,member_id,started_at)
 SELECT reading_id,?,started_at FROM reading_sessions
 WHERE reading_id=? AND intake_id=? AND verifier=? AND expires_at>unixepoch() AND EXISTS (SELECT 1 FROM member_sessions ms JOIN members u ON u.id=ms.member_id
 WHERE ms.digest=? AND ms.member_id=? AND ms.expires_at>unixepoch() AND u.revoked_at IS NULL)
 ON CONFLICT(reading_id) DO UPDATE SET member_id=excluded.member_id
 WHERE member_readings.member_id=excluded.member_id RETURNING reading_id`)
		.bind(
			owner,
			id,
			row.intake_id,
			row.verifier,
			await sessionDigest(request),
			owner,
		)
		.first();
	return status(linked ? 204 : (await current(request, env)) ? 404 : 401);
}

function check(ok) {
	if (!ok) throw new Error("Invalid saved reading");
}

function exact(value, keys) {
	check(
		value &&
			Object.keys(value).length === keys.length &&
			keys.every((k) => Object.hasOwn(value, k)),
	);
}

function key(text) {
	return typeof text === "string" && /^[a-z0-9_-]{1,64}$/.test(text);
}

function selection(row) {
	const value = JSON.parse(row.selection_json);
	exact(value, ["category", "question_type", "relationship_status"]);
	check(["life", "work", "love", "money"].includes(value.category));
	check(
		[
			"direction",
			"clarify",
			"commitment",
			"breakup",
			"reconcile",
			"contact",
			"feelings",
			"outcome",
		].includes(value.question_type),
	);
	check(
		value.category === "love"
			? key(value.relationship_status)
			: value.relationship_status === null,
	);
	check(row.expires_at === row.started_at + 2592000 && decode(row.id, 16));
	return value;
}

function cursor(row) {
	return base64(encoder.encode(`${row.started_at}.${row.id}`));
}

function pageAnchor(search) {
	if (!search.has("cursor")) return [Number.MAX_SAFE_INTEGER, ""];
	const value = search.get("cursor");
	if (search.getAll("cursor").length !== 1 || !/^[\w-]{32,52}$/.test(value))
		return null;
	try {
		const [time, id] = atob(
			value.replaceAll("-", "+").replaceAll("_", "/"),
		).split(".");
		const started_at = Number(time);
		if (
			Number.isSafeInteger(started_at) &&
			started_at > 0 &&
			decode(id, 16) &&
			cursor({ started_at, id }) === value
		)
			return [started_at, id];
	} catch {
		return null;
	}
	return null;
}

async function list(request, db, owner) {
	const anchor = pageAnchor(new URL(request.url).searchParams);
	if (!anchor) return status(400);
	const { results } = await db
		.prepare(`SELECT s.reading_id AS id,s.selection_json,s.started_at,s.expires_at,
 s.expansion_json IS NOT NULL AS expanded FROM member_readings m
 JOIN reading_sessions s ON s.reading_id=m.reading_id
 WHERE m.member_id=? AND (m.started_at,m.reading_id)<(?,?) AND s.expires_at>unixepoch()
 ORDER BY m.started_at DESC,m.reading_id DESC LIMIT 21`)
		.bind(owner, ...anchor)
		.all();
	const items = results.slice(0, 20).map((row) => {
		const { category, question_type } = selection(row);
		return {
			id: row.id,
			category,
			question_type,
			started_at: row.started_at,
			expires_at: row.expires_at,
			expanded: Boolean(row.expanded),
		};
	});
	return json({
		items,
		next_cursor: results.length > 20 ? cursor(items[19]) : null,
	});
}

async function stage(rows, number, manifest) {
	const { bytes, parts, digest } = JSON.parse(manifest);
	const pieces = rows.filter((r) => r.stage === number);
	check(pieces.length > 0 && pieces.length === parts);
	const text = pieces
		.map((row, index) => {
			check(
				row.part === index &&
					row.text.length > 0 &&
					encoder.encode(row.text).length <= 32768,
			);
			return row.text;
		})
		.join("");
	const data = encoder.encode(text);
	check(data.length === bytes);
	const hash = await sha(data);
	check(
		Array.from(hash, (x) => x.toString(16).padStart(2, "0"))
			.join("")
			.toUpperCase() === digest,
	);
	return JSON.parse(text);
}

function nonempty(s) {
	return typeof s === "string" && s.trim().length > 0;
}

function result(value, min) {
	if (value.state === "needs_owner") {
		exact(value, ["state"]);
		return { status: "needs_owner", text_th: ["ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม"] };
	}
	exact(value, ["state", "blocks"]);
	const blocks = value.blocks;
	check(
		value.state === "ready" &&
			Array.isArray(blocks) &&
			blocks.length >= min &&
			blocks.length <= 3 &&
			blocks.every(nonempty),
	);
	return { status: "answered", text_th: blocks };
}

function validateCard(card, position, keys) {
	exact(card, ["card_key", "position", "display_name"]);
	check(
		card.position === position &&
			nonempty(card.display_name) &&
			key(card.card_key) &&
			!keys.has(card.card_key),
	);
	keys.add(card.card_key);
}

async function detail(db, id, owner) {
	const { results: rows } = await db
		.prepare(`SELECT s.reading_id AS id,s.release_id,s.selection_json,s.started_at,s.expires_at,
 s.baseline_json,s.expansion_json,p.stage,p.part,p.text FROM reading_sessions s
 JOIN member_readings m ON m.reading_id=s.reading_id
 LEFT JOIN reading_stage_parts p ON p.reading_id=s.reading_id
 WHERE s.reading_id=? AND m.member_id=? AND s.expires_at>unixepoch()
 ORDER BY p.stage,p.part`)
		.bind(id, owner)
		.all();
	const row = rows[0];
	if (!row) return status(404);
	check(key(row.release_id));
	const first = await stage(rows, 1, row.baseline_json);
	exact(first, ["cards", "result"]);
	check(Array.isArray(first.cards) && first.cards.length === 3);
	const keys = new Set();
	first.cards.forEach((card, i) => {
		validateCard(card, positions[i], keys);
	});
	const baseline = { cards: first.cards, result: result(first.result, 3) };
	let expansion = null;
	if (row.expansion_json !== null) {
		const fourth = await stage(rows, 2, row.expansion_json);
		exact(fourth, ["card", "result", "advice_target"]);
		validateCard(fourth.card, "expansion", keys);
		const target = fourth.advice_target;
		check(
			first.result.state === "ready" &&
				(target === null ||
					(positions.includes(target) && fourth.result.state === "ready")),
		);
		expansion = {
			card: fourth.card,
			result: result(fourth.result, 1),
			advice_target: target,
		};
	} else check(rows.every((r) => r.stage === 1));
	return json({
		id,
		release_id: row.release_id,
		selection: selection(row),
		started_at: row.started_at,
		expires_at: row.expires_at,
		baseline,
		expansion,
	});
}

export async function history(request, env, path, member) {
	if (!member?.id) return status(401);
	try {
		const db = env.DB;
		if (path === "/history" && request.method === "GET")
			return await list(request, db, member.id);
		const id = /^\/history\/([\w-]{22})$/.exec(path)?.[1];
		if (!decode(id, 16)) return status(404);
		if (request.method === "POST")
			return await save(request, env, id, member.id);
		if (request.method === "GET") return await detail(db, id, member.id);
		if (request.method === "DELETE") {
			const deleted = await db
				.prepare(`DELETE FROM reading_sessions WHERE reading_id=? AND expires_at>unixepoch()
 AND EXISTS(SELECT 1 FROM member_readings WHERE reading_id=reading_sessions.reading_id AND member_id=?) AND EXISTS (SELECT 1 FROM member_sessions ms JOIN members u ON u.id=ms.member_id
 WHERE ms.digest=? AND ms.member_id=? AND ms.expires_at>unixepoch() AND u.revoked_at IS NULL)
 RETURNING reading_id`)
				.bind(id, member.id, await sessionDigest(request), member.id)
				.first();
			return status(deleted ? 204 : (await current(request, env)) ? 404 : 401);
		}
		return status(405);
	} catch {
		return status(503);
	}
}
