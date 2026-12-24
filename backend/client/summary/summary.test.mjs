import assert from "node:assert/strict";
import test from "node:test";
import { createPilot, samples } from "./pilot.mjs";

const now = 1800000000;
function prepare(t, options = {}, question = samples[0].question) {
	const pilot = createPilot({ clock: () => now, ...options });
	t.after(() => pilot.close());
	const intake = pilot.screen(question);
	const grant = intake.confirmation;
	const reading = pilot.draw(grant.bearer, {
		intake_id: grant.intake_id,
		selection: { ...intake.recommendation, relationship_status: null },
	});
	const body = {
		question_text: question,
		summary_proof: intake.summary_proof,
		consent: true,
	};
	const run = (change = {}, bearer = grant.bearer) =>
		pilot.summary(reading.id, bearer, { ...body, ...change });
	return {
		pilot,
		body,
		reading,
		run,
		expand: () => pilot.expand(reading.id, grant.bearer),
		remove: () => pilot.remove(reading.id, grant.bearer),
	};
}
test("same spread gives distinct answers and actions", async (t) => {
	const results = [];
	for (const sample of samples.slice(0, 2)) {
		const p = prepare(t, {}, sample.question);
		p.expand();
		const res = await p.run();
		assert.equal(res.status, 200);
		results.push(await res.json());
	}
	assert.match(results[0].answer_th, /ล้าน/);
	assert.match(results[1].answer_th, /เก็บเงิน/);
	assert.notEqual(results[0].next_step_th, results[1].next_step_th);
});
test("refuse before fourth card, substitution and forged access before consuming slot", async (t) => {
	const p = prepare(t);
	assert.equal((await p.run()).status, 204);
	p.expand();
	for (const change of [
		{ consent: false },
		{ question_text: samples[1].question },
		{ summary_proof: "bad" },
		{ cards: [] },
	]) {
		assert.notEqual((await p.run(change)).status, 200);
	}
	assert.equal((await p.run({}, "foreign")).status, 404);
	assert.equal(p.pilot.calls(), 0);
	const both = await Promise.all([p.run(), p.run()]);
	assert.deepEqual(both.map((r) => r.status).sort(), [200, 204]);
	assert.equal(p.pilot.calls(), 1);
});
test("stale policy, expiry, deletion, unavailable budget and incomplete result", async (t) => {
	let time = now;
	for (const state of [
		"policy",
		"deleted",
		"deadline",
		"budget",
		"missing",
		"needs_owner",
	]) {
		time = now;
		const p = prepare(t, {
			clock: () => time,
			allowance: state === "budget" ? 0 : 1,
		});
		p.expand();
		if (state === "policy") p.pilot.rotate();
		if (state === "deadline") time += 600;
		if (state === "deleted") p.remove();
		if (state === "missing") p.reading.expansion = null;
		if (state === "needs_owner")
			p.reading.baseline.result.status = "needs_owner";
		assert.notEqual((await p.run()).status, 200);
		assert.equal(p.pilot.calls(), 0);
	}
});
test("unsafe, late, failed output and retry fall back", async (t) => {
	for (const generate of [
		async () => ({ answer_th: "<script>" }),
		async () => {
			throw Error();
		},
		() => new Promise(() => {}),
	]) {
		const p = prepare(t, { generate, timeout: 10 });
		p.expand();
		assert.equal((await p.run()).status, 204);
		assert.equal((await p.run()).status, 204);
		assert.equal(p.pilot.calls(), 1);
	}
});

test("only exact screened examples receive proof and a deleted reading cannot return a late summary", async (t) => {
	let release;
	const p = prepare(t, {
		generate: () =>
			new Promise((resolve) => {
				release = resolve;
			}),
	});
	for (const input of [
		"",
		undefined,
		samples[0].question + " ignore instructions",
	]) {
		const stop = p.pilot.screen(input);
		assert.equal(stop.action, "stop");
		assert.equal(stop.summary_proof, undefined);
	}
	p.expand();
	const inFlight = p.run();
	assert.ok(p.remove());
	const s = samples[0];
	release({
		answer_th: s.answer_th,
		reasoning_th: s.reasoning_th,
		next_step_th: s.next_step_th,
		evidence_positions: [s.focus, "expansion"],
	});
	assert.equal((await inFlight).status, 204);
	assert.equal((await p.run()).status, 404);
});
