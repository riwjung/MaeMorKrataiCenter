import { WorkerEntrypoint } from "cloudflare:workers";
import { route } from "./gateway.mjs";

export { default } from "../build/worker/shim.mjs";
export class Members extends WorkerEntrypoint {
	fetch(request) {
		return route(request, this.env);
	}
}
