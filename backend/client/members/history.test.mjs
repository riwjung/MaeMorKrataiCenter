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
	for (const name of [
		"0003_reading_knowledge",
		"0004_customer_readings",
		"0007_member_identity",
	])
		db.exec(file(`migrations/${name}.sql`));
	db.exec(`INSERT INTO members(id,provider,subject,display_name) VALUES ('a','line','one','same'),('b','google','two','same');
 INSERT INTO knowledge_releases VALUES('fixed','published',1,0,1,zeroblob(32))`);
	const migration = file("migrations/0008_member_history.sql");
	db.exec(migration);
	db.exec(migration);
	let now = 1800000000;
	db.function("unixepoch", () => now);
	for (const owner of ["a", "b"])
		db.prepare("INSERT INTO member_sessions VALUES(?,?,?)").run(
			hash(owner.repeat(64)).toString("base64url"),
			owner,
			now + 604800,
		);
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
					Cookie: owner ? "__Host-mmk-session=" + owner.repeat(64) : "",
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

test("revocation after gateway authentication blocks writes", async (t) => {
	const { call, add, db } = setup(t);
	const saved = add(),
		pending = add(2);
	assert.equal((await call("POST", saved)).status, 204);
	db.exec("UPDATE members SET revoked_at=unixepoch() WHERE id='a'");
	assert.equal((await call("POST", pending)).status, 401);
	assert.equal((await call("DELETE", saved)).status, 401);
	assert.equal(
		db.prepare("SELECT reading_id FROM member_readings").get().reading_id,
		saved,
	);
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
