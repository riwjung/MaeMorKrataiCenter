---
model: sonnet
effort: medium
reason: Apply the exact migration, Worker handler and SQLite regression cases.
---

# History links and routes

Read 00_OVERVIEW.md first. Run the blocks in order in backend using bash and Node 24.

## Harness

```sh
set -eu
mkdir -p client/members
cat > client/members/history.test.mjs <<'TEST'
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import { history } from "./history.mjs";

const file = (name) =>
	readFileSync(new URL(`../../${name}`, import.meta.url), "utf8");
const rust = file("engine-a/tests/reading_records.rs");
function fixture(name) {
	return JSON.parse(
		rust.match(new RegExp(`${name}[^=]*=\\s*r#"([^\\n]+)"#;`))[1],
	);
}
const selection = fixture("SELECTION");
const base = fixture("BASELINE_READY");
const fourth = fixture("EXPANSION");
const token = Buffer.alloc(32, 3).toString("base64url");
const opaque = (n) => Buffer.alloc(16, n).toString("base64url");
const hash = (value) => createHash("sha256").update(value).digest();

function stage(value) {
	const text = JSON.stringify(value);
	const parts = [];
	let current = "";
	let size = 0;
	for (const c of text) {
		const length = Buffer.byteLength(c);
		if (size + length > 32768) {
			parts.push(current);
			current = "";
			size = 0;
		}
		size += length;
		current += c;
	}
	parts.push(current);
	return {
		parts,
		manifest: JSON.stringify({
			bytes: Buffer.byteLength(text),
			parts: parts.length,
			digest: hash(text).toString("hex").toUpperCase(),
		}),
	};
}

function setup(t) {
	const db = new DatabaseSync(":memory:");
	t.after(() => db.close());
	db.exec("PRAGMA foreign_keys=ON");
	for (const name of ["0003_reading_knowledge", "0004_customer_readings", "0007_member_identity"])
		db.exec(file(`migrations/${name}.sql`));
	db.exec(`INSERT INTO members(id,provider,subject,display_name) VALUES ('a','line','one','same'),('b','google','two','same');
 INSERT INTO knowledge_releases VALUES('fixed','published',1,0,1,zeroblob(32))`);
	const migration = file("migrations/0008_member_history.sql");
	db.exec(migration);
	db.exec(migration);
	let now = 1800000000;
	db.function("unixepoch", () => now);
	for(const owner of ["a","b"])db.prepare("INSERT INTO member_sessions VALUES(?,?,?)").run(hash(owner.repeat(64)).toString("base64url"),owner,now+604800);
	const DB = {
		prepare(sql) {
			const statement = db.prepare(sql);
			return {
				bind(...args) {
					return {
						async first() {
							return statement.get(...args) ?? null;
						},
						async all() {
							return { results: statement.all(...args) };
						},
					};
				},
			};
		},
	};
	function write(id, number, data) {
		data.parts.forEach((text, i) => {
			db.prepare("INSERT INTO reading_stage_parts VALUES(?,?,?,?)").run(
				id,
				number,
				i,
				text,
			);
		});
		db.prepare("INSERT INTO reading_traces VALUES(?,?,?)").run(
			id,
			number,
			fixtureText(),
		);
	}
	function fixtureText() {
		return JSON.stringify(fixture("TRACE"));
	}
	function add(n = 1, record = base, start = now) {
		const id = opaque(n + 50);
		const intake = opaque(n);
		const verifier = createHash("sha256")
			.update("mmk:reading-session:v1\0")
			.update(intake)
			.update(hash(Buffer.from(token, "base64url")))
			.digest("base64url");
		const data = stage(record);
		db.prepare(
			"INSERT INTO reading_sessions VALUES(?,?,?,'fixed',?,?,NULL,?,?)",
		).run(
			id,
			intake,
			verifier,
			JSON.stringify(selection),
			data.manifest,
			start,
			start + 2592000,
		);
		write(id, 1, data);
		return id;
	}
	function expand(id) {
		const data = stage(fourth);
		db.prepare(
			"UPDATE reading_sessions SET expansion_json=? WHERE reading_id=?",
		).run(data.manifest, id);
		write(id, 2, data);
	}
	async function call(
		method,
		id = "",
		owner = "a",
		bearer = token,
		body = { member_id: owner },
		query = "",
	) {
		const path = `/history${id ? `/${id}` : ""}`;
		const request = new Request(
			`https://example.test/v1/member${path}${query}`,
			{
				method,
				headers: {
					"Content-Type": "application/json",
					Cookie: owner ? "__Host-mmk-session="+owner.repeat(64) : "",
					...(bearer ? { Authorization: `Bearer ${bearer}` } : {}),
				},
				body: method === "POST" ? JSON.stringify(body) : undefined,
			},
		);
		const response = await history(
			request,
			{ DB },
			path,
			owner ? { id: owner } : null,
		);
		assert.equal(response.headers.get("cache-control"), "no-store");
		return response;
	}
	return {
		db,
		call,
		add,
		expand,
		expire() {
			now += 2592000;
			db.exec("UPDATE member_sessions SET expires_at=unixepoch()+604800");
		},
	};
}

TEST
```

## Tests

```sh
cat >> client/members/history.test.mjs <<'TEST'
test("save requires a matching account and canonical intake proof", async (t) => {
	const { call, add, db } = setup(t);
	const id = add();
	assert.equal((await call("POST", id, null)).status, 401);
	assert.equal(
		(await call("POST", id, "b", token, { member_id: "a" })).status,
		403,
	);
	for (const value of [
		"",
		`${token}=`,
		Buffer.alloc(32, 4).toString("base64url"),
	])
		assert.equal((await call("POST", id, "a", value)).status, 404);
	db.prepare("UPDATE reading_sessions SET intake_id=?").run(opaque(2));
	assert.equal((await call("POST", id)).status, 404);
	assert.equal(
		db.prepare("SELECT count(*) AS n FROM member_readings").get().n,
		0,
	);
});

test("revocation after gateway authentication blocks writes", async(t)=>{
 const {call,add,db}=setup(t);
 const saved=add(), pending=add(2);
 assert.equal((await call("POST", saved)).status,204);
 db.exec("UPDATE members SET revoked_at=unixepoch() WHERE id='a'");
 assert.equal((await call("POST", pending)).status,401);
 assert.equal((await call("DELETE", saved)).status,401);
 assert.equal(db.prepare("SELECT reading_id FROM member_readings").get().reading_id,saved);
});

test("competing owners, idempotent retry and private access", async (t) => {
	const { call, add, db } = setup(t);
	const id = add();
	const replies = await Promise.all(
		["a", "b"].map((owner) => call("POST", id, owner)),
	);
	assert.deepEqual(replies.map((r) => r.status).sort(), [204, 404]);
	const owner = db
		.prepare("SELECT member_id FROM member_readings")
		.get().member_id;
	const other = owner === "a" ? "b" : "a";
	assert.equal((await call("POST", id, owner)).status, 204);
	assert.equal((await call("POST", id, other)).status, 404);
	assert.equal((await call("POST", id, owner, "")).status, 404);
	assert.deepEqual(await (await call("GET", "", other)).json(), {
		items: [],
		next_cursor: null,
	});
	for (const method of ["GET", "DELETE"])
		assert.equal((await call(method, id, other)).status, 404);
	assert.equal((await call("DELETE", id, owner)).status, 204);
	for (const table of [
		"reading_sessions",
		"reading_stage_parts",
		"reading_traces",
		"member_readings",
	])
		assert.equal(db.prepare(`SELECT count(*) AS n FROM ${table}`).get().n, 0);
	assert.equal((await call("GET", id, owner)).status, 404);
});

test("the guest Saved projection includes later expansion and multipart Thai text", async (t) => {
	const { call, add, expand, db } = setup(t);
	const record = structuredClone(base);
	record.result.blocks[0] = "ก".repeat(22000);
	const id = add(1, record);
	assert.equal((await call("POST", id)).status, 204);
	const expected = {
		id,
		release_id: "fixed",
		selection,
		started_at: 1800000000,
		expires_at: 1802592000,
		baseline: {
			cards: base.cards,
			result: { status: "answered", text_th: record.result.blocks },
		},
		expansion: null,
	};
	const read = async () => (await call("GET", id, "a", "")).json();
	assert.deepEqual(await read(), expected);
	expand(id);
	assert.deepEqual(await read(), {
		...expected,
		expansion: {
			card: fourth.card,
			result: { status: "answered", text_th: fourth.result.blocks },
			advice_target: "future",
		},
	});
	assert.deepEqual(await (await call("GET")).json(), {
		items: [
			{
				id,
				category: "love",
				question_type: "feelings",
				started_at: 1800000000,
				expires_at: 1802592000,
				expanded: true,
			},
		],
		next_cursor: null,
	});
	db.exec(
		"UPDATE reading_stage_parts SET text=replace(text,'four','evil') WHERE stage=2",
	);
	assert.equal((await call("GET", id)).status, 503);
	db.exec("DELETE FROM reading_sessions");
	assert.equal(
		db.prepare("SELECT count(*) AS n FROM member_readings").get().n,
		0,
	);
});

test("needs_owner fallback and immediate expiry before cleanup", async (t) => {
	const { call, add, expire } = setup(t);
	const id = add(1, fixture("BASELINE_NEEDS_OWNER"));
	await call("POST", id);
	assert.deepEqual((await (await call("GET", id)).json()).baseline.result, {
		status: "needs_owner",
		text_th: ["ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม"],
	});
	expire();
	for (const method of ["POST", "GET", "DELETE"])
		assert.equal((await call(method, id)).status, 404);
	assert.deepEqual(await (await call("GET")).json(), {
		items: [],
		next_cursor: null,
	});
});

test("keyset pages retain ties after deletion of the last item", async (t) => {
	const { call, add } = setup(t);
	const ids = [];
	for (let i = 1; i <= 23; i++) {
		const id = add(i, base, i === 1 ? 1799999999 : 1800000000);
		ids.push(id);
		assert.equal((await call("POST", id)).status, 204);
	}
	const oldest = ids.shift();
	const ordered = [...ids.sort().reverse(), oldest];
	const first = await (await call("GET")).json();
	assert.equal(first.items.length, 20);
	assert.equal((await call("DELETE", first.items[19].id)).status, 204);
	const last = await (
		await call("GET", "", "a", "", null, `?cursor=${first.next_cursor}`)
	).json();
	assert.equal(last.next_cursor, null);
	assert.deepEqual(
		[...first.items, ...last.items].map((r) => r.id),
		ordered,
	);
	assert.equal(
		(await call("GET", "", "a", "", null, "?cursor=bad")).status,
		400,
	);
});
TEST
```

## Red

Expect ERR_MODULE_NOT_FOUND for history.mjs.

```sh
if red=$(node --test client/members/history.test.mjs 2>&1); then exit 1; fi
printf '%s\n' "$red" | grep ERR_MODULE_NOT_FOUND
```

## Implementation

```sh
cat > migrations/0008_member_history.sql <<'SQL'
CREATE TABLE IF NOT EXISTS member_readings (
    reading_id TEXT PRIMARY KEY NOT NULL REFERENCES reading_sessions (reading_id) ON DELETE CASCADE,
    member_id TEXT NOT NULL REFERENCES members (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL CHECK (started_at > 0)
);

CREATE INDEX IF NOT EXISTS member_readings_page
    ON member_readings (member_id, started_at DESC, reading_id DESC);
SQL
cat > client/members/history.mjs <<'MODULE'
import {current,sessionDigest} from "./identity.mjs";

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
		.bind(owner, id, row.intake_id, row.verifier, await sessionDigest(request), owner)
		.first();
	return status(linked ? 204 : (await current(request,env)) ? 404 : 401);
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
			return status(deleted ? 204 : (await current(request,env)) ? 404 : 401);
		}
		return status(405);
	} catch {
		return status(503);
	}
}
MODULE
```

## Green

Expect six passing tests, no failures and no syntax or Biome diagnostics.

```sh
node --test client/members/history.test.mjs
node --check client/members/history.mjs
node --check client/members/history.test.mjs
npm --prefix client run check:members -- --write
npm --prefix client run check:members
npm --prefix client run test:members
```
