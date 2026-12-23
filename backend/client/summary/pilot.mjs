// Loopback simulator. No Worker imports this module.
import {
	createHash,
	createHmac,
	randomBytes,
	timingSafeEqual,
} from "node:crypto";
import { DatabaseSync } from "node:sqlite";

const spread = [
	["three-of-wands", "3 ไม้", "past"],
	["ace-of-cups", "1 ถ้วย", "present"],
	["six-of-swords", "6 ดาบ", "future"],
	["five-of-swords", "5 ดาบ", "expansion"],
].map(([card_key, display_name, position]) => ({
	card_key,
	display_name,
	position,
}));

const money = [
	"คุณมองหาโอกาสเพิ่มรายได้ในระยะยาว",
	"ลองสังเกตอารมณ์เวลาจ่ายเงินให้ตัวเองและคนที่รัก",
	"การปรับแผนทีละขั้นช่วยให้การเงินเดินหน้าต่อได้",
	"ระวังแรงกดดันที่ทำให้ต้องพิสูจน์ตัวเอง เลือกใช้แรงกับสิ่งที่มีคุณค่า",
];
export const samples = [
	{
		question: "จะได้เงินล้านไหม",
		category: "money",
		text: money,
		answer_th:
			"เงินล้านยังเป็นเป้าหมายที่มีโอกาสไปถึงค่ะ แต่การฝืนทำทุกทางพร้อมกันอาจทำให้คุณหมดแรงก่อน",
		reasoning_th:
			"3 ไม้ชวนให้มองหาช่องทางเพิ่มรายได้ ส่วน 5 ดาบชวนให้เลือกว่าทางไหนคุ้มแรง ทางไหนทำเพียงเพราะอยากพิสูจน์ตัวเอง",
		next_step_th:
			"ลองเลือกช่องทางที่เห็นผลชัดที่สุดหนึ่งทาง แล้วทบทวนว่าแต่ละเดือนพาคุณเข้าใกล้เงินล้านแค่ไหนนะคะ",
		focus: "past",
	},
	{
		question: "เงินที่หามาได้ทำไมเก็บไม่อยู่",
		category: "money",
		text: money,
		answer_th: "ถ้าเก็บเงินไม่อยู่ แม่หมออยากชวนดูว่าความกดดันมีส่วนกับการใช้เงินแค่ไหนค่ะ",
		reasoning_th:
			"1 ถ้วยชวนสังเกตความสุขตอนใช้เงิน พอมี 5 ดาบมาขยาย ลองดูว่าบางครั้งคุณซื้อเพราะอยากได้จริง ๆ หรือเพราะอยากให้คนอื่นยอมรับ",
		next_step_th:
			"ลองหยิบรายจ่ายล่าสุดมาหนึ่งรายการ ถ้าไม่มีใครเห็น คุณยังอยากจ่ายเท่าเดิมไหมคะ",
		focus: "present",
	},
	{
		question: "ช่วงนี้ burnout ควรเปลี่ยนงานดีไหม",
		category: "work",
		text: [
			"คุณเริ่มมองหาทางใหม่",
			"ใจต้องการพื้นที่ให้พัก",
			"การค่อย ๆ ขยับไปทางใหม่อาจช่วยให้ไปต่อได้",
			"อย่าเพิ่งตัดสินใจตอนเหนื่อยกับความขัดแย้ง",
		],
		answer_th:
			"ถ้าช่วงนี้หมดไฟ แม่หมออยากให้ลองสำรวจงานใหม่ได้เลยค่ะ แต่ให้เวลาตัวเองพักก่อนตัดสินใจลาออก",
		reasoning_th:
			"6 ดาบชวนให้ค่อย ๆ ขยับไปหาสภาพงานที่เหมาะกับคุณ ส่วน 5 ดาบเตือนว่าความเหนื่อยจากการต้องต่อสู้อาจทำให้เราอยากออกไปให้เร็วที่สุด",
		next_step_th:
			"ลองเขียนหนึ่งเรื่องที่อยากให้ต่างจากงานเดิม แล้วใช้ข้อนั้นเป็นคำถามเวลาคุยกับที่ทำงานใหม่ค่ะ",
		focus: "future",
	},
];
const random = (n) => randomBytes(n).toString("base64url");
const digest = (value) => createHash("sha256").update(value).digest("hex");
const pair = (category) => ({ category, question_type: "direction" });
const result = (lines) => ({ status: "answered", text_th: lines });
const empty = () => new Response(null, { status: 204 });
const missing = () =>
	Response.json(
		{ request_id: random(12), code: "NOT_FOUND", message: "Unavailable" },
		{ status: 404 },
	);
function output(s) {
	return {
		answer_th: s.answer_th,
		reasoning_th: s.reasoning_th,
		next_step_th: s.next_step_th,
		evidence_positions: [s.focus, "expansion"],
	};
}
export function createPilot({
	clock = () => Math.floor(Date.now() / 1000),
	allowance = 20,
	timeout = 10000,
	generate = async ({ question }) =>
		output(samples.find((s) => s.question === question)),
} = {}) {
	const db = new DatabaseSync(":memory:");
	db.exec("CREATE TABLE reservations (id TEXT PRIMARY KEY)");
	const reserve = db.prepare(
		"INSERT OR IGNORE INTO reservations SELECT ? WHERE (SELECT COUNT(*) FROM reservations) < ?",
	);
	const sessions = new Map(),
		grants = new Map(),
		key = randomBytes(32);
	let policy = 1,
		calls = 0;
	const sign = (grant, question) =>
		createHmac("sha256", key)
			.update(JSON.stringify([grant, question]))
			.digest("base64url");
	const options = {
		release_generation: 1,
		supported_pairs: ["money", "work"].map(pair),
		relationship_statuses: [],
		suggestions: [],
	};
	function screen(question) {
		const sample = samples.find((s) => s.question === question);
		if (!sample)
			return {
				action: "stop",
				reason: "equivocal",
				message: "โหมดจำลองรองรับเฉพาะคำถามตัวอย่าง",
			};
		const bearer = random(32),
			intake_id = random(16),
			expires_at = clock() + 600;
		const grant = {
			intake_id,
			expires_at,
			policy,
			release: "pilot",
			pair: pair(sample.category),
			owner: digest(bearer),
		};
		grants.set(intake_id, grant);
		return {
			action: "proceed",
			reason: "ready",
			message: "",
			recommendation: grant.pair,
			options,
			confirmation: { intake_id, bearer, expires_at },
			summary_proof: sign(grant, question),
		};
	}
	function draw(bearer, body) {
		const g = grants.get(body.intake_id),
			s = body.selection;
		if (
			!g ||
			g.owner !== digest(bearer) ||
			g.expires_at <= clock() ||
			g.policy !== policy ||
			s?.category !== g.pair.category ||
			s.question_type !== g.pair.question_type ||
			s.relationship_status !== null
		)
			return null;
		if (g.id) return sessions.get(g.id)?.reading;
		const text = samples.find((v) => v.category === s.category).text;
		const reading = {
			id: random(16),
			release_id: g.release,
			started_at: clock(),
			expires_at: clock() + 2592000,
			selection: { ...g.pair, relationship_status: null },
			baseline: { cards: spread.slice(0, 3), result: result(text.slice(0, 3)) },
			expansion: null,
		};
		sessions.set(reading.id, { reading, grant: { ...g }, fourth: text[3] });
		g.id = reading.id;
		return reading;
	}
	function own(id, bearer) {
		const row = sessions.get(id);
		return row &&
			row.grant.owner === digest(bearer) &&
			row.reading.expires_at > clock()
			? row
			: null;
	}
	function expand(id, bearer) {
		const row = own(id, bearer);
		if (!row) return null;
		row.reading.expansion ??= {
			card: spread[3],
			result: result([row.fourth]),
			advice_target: null,
		};
		return row.reading;
	}
	async function summary(id, bearer, body) {
		const row = own(id, bearer);
		if (!row) return missing();
		const { reading: r, grant: g } = row;
		const {
			question_text: question,
			summary_proof: proof,
			consent,
		} = body ?? {};
		if (
			consent !== true ||
			Object.keys(body).length !== 3 ||
			typeof question !== "string" ||
			!question ||
			Array.from(question).length > 300 ||
			typeof proof !== "string" ||
			!/^[\w-]{43}$/.test(proof) ||
			!timingSafeEqual(Buffer.from(proof), Buffer.from(sign(g, question)))
		)
			return missing();
		const s = samples.find((v) => v.question === question);
		const valid = () =>
			own(id, bearer) === row &&
			g.policy === policy &&
			clock() < g.expires_at &&
			r.release_id === g.release &&
			r.selection.category === g.pair.category &&
			r.selection.question_type === g.pair.question_type &&
			r.expansion?.result.status === "answered" &&
			r.baseline.result.status === "answered";
		if (
			!valid() ||
			!s ||
			s.category !== r.selection.category ||
			r.expansion.advice_target !== null ||
			JSON.stringify([...r.baseline.cards, r.expansion.card]) !==
				JSON.stringify(spread) ||
			JSON.stringify([
				...r.baseline.result.text_th,
				...r.expansion.result.text_th,
			]) !== JSON.stringify(s.text)
		)
			return empty();
		if (!Number.isSafeInteger(allowance) || !reserve.run(id, allowance).changes)
			return empty();
		let timer;
		try {
			calls++;
			const expected = output(s);
			const value = await Promise.race([
				generate(
					structuredClone({
						question,
						selection: r.selection,
						baseline: r.baseline,
						expansion: r.expansion,
					}),
				),
				new Promise((resolve) => {
					timer = setTimeout(() => resolve(null), Math.min(timeout, 10000));
				}),
			]);
			// Only the exact reviewed synthetic output for this spread may be shown.
			if (!valid() || JSON.stringify(value) !== JSON.stringify(expected))
				return empty();
			return Response.json(expected);
		} catch {
			return empty();
		} finally {
			clearTimeout(timer);
		}
	}
	return {
		screen,
		draw,
		expand,
		summary,
		options,
		calls: () => calls,
		rotate: () => policy++,
		get: (id, b) => own(id, b)?.reading,
		remove: (id, b) => !!own(id, b) && sessions.delete(id),
		close: () => db.close(),
	};
}
