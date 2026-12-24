import assert from "node:assert/strict";
import test from "node:test";
import { route } from "./gateway.mjs";

const origin = "https://site.test";
const env = {
	MEMBER_ORIGIN: origin,
	PUBLIC_RATE_LIMITER: { limit: async () => ({ success: true }) },
};
const call = (path, options = {}, bindings = env) =>
	route(new Request(origin + "/v1/member/" + path, options), bindings);
test("reject foreign origins, invalid paths, oversize requests and throttle before accessing D1", async () => {
	const post = { method: "POST", headers: { origin } };
	for (const [response, expected] of [
		[await call("logout", { method: "POST" }), 403],
		[
			await call("login/google", {
				method: "POST",
				headers: { origin: "https://other.test" },
			}),
			403,
		],
		[
			await call(
				"session",
				{},
				{ ...env, MEMBER_ORIGIN: "https://other.test" },
			),
			403,
		],
		[await call("history/unknown"), 404],
		[
			await call("history/" + "r".repeat(22), {
				...post,
				body: "a".repeat(1025),
			}),
			413,
		],
		[
			await call(
				"session",
				{},
				{
					...env,
					PUBLIC_RATE_LIMITER: { limit: async () => ({ success: false }) },
				},
			),
			429,
		],
	]) {
		assert.equal(response.status, expected);
		const error = await response.json();
		assert.ok(error.request_id);
		assert.equal(error.code, "MEMBER_REQUEST_FAILED");
		assert.equal(error.message, "Member request failed");
		assert.match(response.headers.get("cache-control"), /no-store/);
	}
});
