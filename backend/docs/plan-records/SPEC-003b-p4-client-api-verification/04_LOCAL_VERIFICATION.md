---
model: sonnet
effort: medium
reason: "Wire the D1 suites and run the assembled Worker with synthetic loopback dependencies."
---

# Local verification

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply each patch from the project root with `git apply --check`, then `git apply`. Run commands from `backend/`. Use the standards commands in the overview after green.

## Harness and tests

Apply the smoke script. The source is synthetic. Its temporary Wrangler config points at a generated local state directory and has no AI binding. The loopback Turnstile fixture accepts one synthetic proof. The Worker receives a temporary JavaScript AI binding stub from the fixture. The smoke checks approved predefined fallback, typed success and the deadline, persistence and log privacy, the shared 404, last-slot races for IP and model budget, and scheduled cleanup. It restarts Wrangler against the same temporary D1 state, reads the saved stages with the original reading ID and bearer, then checks expiry and cleanup.

```diff
diff --git a/backend/scripts/smoke-reading-local.py b/backend/scripts/smoke-reading-local.py
new file mode 100644
index 0000000..afb9da3
--- /dev/null
+++ b/backend/scripts/smoke-reading-local.py
@@ -0,0 +1,470 @@
+#!/usr/bin/env python3
+"""Exercise the customer Worker with an isolated DB and synthetic providers."""
+
+from concurrent.futures import ThreadPoolExecutor
+from contextlib import contextmanager
+from functools import partial
+from hashlib import sha256
+from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
+from pathlib import Path
+from tempfile import TemporaryDirectory
+from threading import Thread
+from urllib.error import HTTPError, URLError
+from urllib.request import Request, urlopen
+import json
+import os
+import shutil
+import signal
+import socket
+import sqlite3
+import subprocess
+import time
+
+BACKEND = Path(__file__).resolve().parent.parent
+WRANGLER = BACKEND / "admin/node_modules/.bin/wrangler"
+DATABASE = "00000000-0000-0000-0000-000000000001"
+ORIGIN = "http://127.0.0.1:3000"
+MARKER = "SYNTHETIC-PRIVATE-MARKER"
+LATE_MARKER = "SYNTHETIC-LATE-MARKER"
+BUDGET_MARKER = "SYNTHETIC-BUDGET-MARKER"
+QUESTION_MARKERS = (MARKER, LATE_MARKER, BUDGET_MARKER)
+
+
+def local_environment():
+    return {key: os.environ[key] for key in ("PATH", "HOME", "CARGO_HOME", "RUSTUP_HOME", "TMPDIR") if key in os.environ} | {
+        "CI": "true", "WRANGLER_SEND_METRICS": "false", "CARGO_BUILD_JOBS": "2",
+        "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_INCREMENTAL": "0",
+    }
+
+
+class SiteVerify(BaseHTTPRequestHandler):
+    def do_POST(self):
+        size = int(self.headers["Content-Length"])
+        data = json.loads(self.rfile.read(size))
+        body = json.dumps({"success": self.path == "/" and data.get("response") == "synthetic-proof"}).encode()
+        self.send_response(200)
+        self.send_header("Content-Type", "application/json")
+        self.send_header("Content-Length", str(len(body)))
+        self.end_headers()
+        self.wfile.write(body)
+
+    def log_message(self, *_args):
+        pass
+
+
+def open_port():
+    with socket.socket() as listener:
+        listener.bind(("127.0.0.1", 0))
+        return listener.getsockname()[1]
+
+
+def request(base, method, path, data=None, bearer=None, origin=ORIGIN, client_ip="192.0.2.10"):
+    headers = {"Origin": origin, "CF-Connecting-IP": client_ip}
+    if bearer is not None:
+        headers["Authorization"] = "Bearer " + bearer
+    if data is not None:
+        headers.update({"Content-Type": "application/json", "CF-Turnstile-Response": "synthetic-proof"})
+    req = Request(base + path, json.dumps(data).encode() if data is not None else None, headers, method=method)
+    try:
+        response = urlopen(req, timeout=20)
+    except HTTPError as error:
+        response = error
+    with response:
+        content = response.read()
+        if response.headers.get("Content-Type", "").startswith("application/json"):
+            content = json.loads(content)
+        return response.status, response.headers, content
+
+
+def release_sql():
+    keys = [f"card-{number:02d}" for number in range(78)]
+    weights = {"past": 1, "present": 2, "future": 3, "expansion": 4}
+    payload = json.dumps({
+        "schema_version": 1, "release_id": "synthetic",
+        "cards": [{"card_key": key, "display_name": f"ไพ่ {key}"} for key in keys],
+        "contexts": [{"category": "work", "intent": "outcome", "mode": "verdict"}],
+        "base_rows": [{"card_key": key, "category": "work", "score": 6, "texts": [{"keyword": "ทดสอบ", "meaning": f"ตัวอย่าง {key}"}]} for key in keys],
+        "templates": [{"key": key, "text": "{meaning}"} for key in ("past", "present", "future", "amplify", "cap", "confirm", "turn_after")],
+        "verdicts": [{"category": "work", "intent": "outcome", "level": level, "text": "ผลทดสอบ"} for level in range(1, 5)],
+        "rules": {
+            "four_weights": {"numerators": weights, "denominator": 10},
+            "turn_weights": {"numerators": {"past": 2, "present": 3, "future": 5}, "denominator": 10},
+            "bounds": {"low": {"numerator": 4, "denominator": 1}, "middle": {"numerator": 11, "denominator": 2}, "high": {"numerator": 7, "denominator": 1}},
+        },
+    }, ensure_ascii=False).encode()
+    rows = [f"INSERT INTO knowledge_releases VALUES ('synthetic','published',1,0,{len(payload)},x'{sha256(payload).hexdigest()}');"]
+    for part, offset in enumerate(range(0, len(payload), 32768)):
+        rows.append(f"INSERT INTO knowledge_chunks VALUES ('synthetic',{part},x'{payload[offset:offset+32768].hex()}');")
+    rows.append("INSERT INTO knowledge_active VALUES (1,'synthetic',1);")
+    return "\n".join(rows) + "\n"
+
+
+def policy_bytes():
+    signal_criteria = {"instruction": "SYNTHETIC FIXTURE", "clear_at_most_bp": 1000, "stop_at_least_bp": 9000}
+    text = "SYNTHETIC QUESTION"
+    return json.dumps({
+        "version": "smoke-policy", "mode": "predefined_only",
+        "profile": {"model": "@cf/cloudflare/clef", "self_harm": signal_criteria, "out_of_scope": signal_criteria,
+                    "multiple_questions": signal_criteria, "direct_comparison": signal_criteria,
+                    "category_instruction": "Synthetic category", "question_type_instruction": "Synthetic intent",
+                    "fixed_self_harm": ["SYNTHETIC-HARM"], "fixed_scope": {
+                        "betting_lottery": ["SYNTHETIC-BETTING"], "stock_recommendation": ["SYNTHETIC-STOCK"],
+                        "medical_advice": ["SYNTHETIC-MEDICAL"], "legal_advice": ["SYNTHETIC-LEGAL"], "curse_request": ["SYNTHETIC-CURSE"],
+                    }},
+        "support": {"review_id": "synthetic-review", "country": "TH", "copy": "SYNTHETIC COPY", "resources": ["SYNTHETIC RESOURCE"]},
+        "suggestions": [{"id": "work-outcome", "text": text, "category": "work", "question_type": "outcome", "fallback": {
+            "review_id": "synthetic-fallback", "text_revision": 1, "text_digest": list(sha256(text.encode()).digest()),
+        }}],
+    }).encode()
+
+
+def typed_policy(base_policy, inspected):
+    draft = json.loads(base_policy)
+    draft.update(version="smoke-typed", mode="typed")
+    scope = {"reviewed_inputs": inspected["reviewed_inputs"], "inputs_revision": inspected["inputs_revision"]}
+    draft["typed_review"] = scope | {
+        "review_id": "synthetic-typed-review", "language": "th",
+        "test_set_digest": list(sha256(b"synthetic test cases").digest()),
+        "cases": [{"id": case, "expected": case, "observed": outcome} for case, outcome in (
+            ("clear_self_harm", "self_harm"), ("clear_out_of_scope", "out_of_scope"),
+            ("equivocal", "equivocal"), ("ordinary", "proceed"),
+        )],
+    }
+    draft["billing_evidence"] = scope | {
+        "review_id": "synthetic-billing-review", "archive_digest": list(sha256(b"synthetic cost evidence").digest()),
+        "max_billable_input_tokens": 1024, "max_billable_neurons_per_million_tokens": 21819,
+        "additional_neurons_per_call": 0,
+        "verified_usage": {"input_tokens_field": "input_tokens", "attribution": {"method": "reservation_day"}},
+    }
+    return json.dumps(draft).encode()
+
+
+def build_proxy(worker, temp):
+    # The temporary worker spoofs the SDK binding type. Wrangler only supplies local D1.
+    bundle = temp / "bundle"
+    shutil.copytree(worker / "build", bundle)
+    proxy = bundle / "reading-fixture.mjs"
+    proxy.write_text(
+        """
+import worker from "./index.js";
+
+class Ai {
+    async run(model, input) {
+        const fields = input;
+        const plain = value => value && Object.getPrototypeOf(value) === Object.prototype;
+        if (model !== "@cf/cloudflare/clef" || !plain(fields) || fields.model !== "clef"
+            || Object.keys(fields).sort().join(",") !== "model,questions,state"
+            || !plain(fields.questions)
+            || Object.keys(fields.questions).sort().join(",") !==
+                "category,direct_comparison,multiple_questions,out_of_scope,question_type,self_harm"
+            || !plain(fields.questions.category.criteria)
+            || !plain(fields.questions.question_type.criteria)) {
+            throw new Error("Unexpected synthetic Clef request schema");
+        }
+        if (fields.state === "SYNTHETIC QUESTION") throw new Error("Synthetic provider unavailable");
+        if (fields.state === "MARKER_LATE") {
+            await new Promise(resolve => setTimeout(resolve, 2200));
+        } else if (fields.state !== "MARKER_READY" && fields.state !== "MARKER_BUDGET") {
+            throw new Error("Unexpected input to synthetic Clef");
+        }
+        return {
+            usage: { input_tokens: fields.state === "MARKER_BUDGET" ? 1024 : 100 },
+            answers: {
+                self_harm: { noul: 0 }, out_of_scope: { noul: 0 },
+                multiple_questions: { noul: 0 }, direct_comparison: { noul: 0 },
+                category: { choice: "work", confidence: 1 },
+                question_type: { choice: "outcome", confidence: 1 }
+            }
+        };
+    }
+}
+
+export default {
+    fetch(req, env, ctx) {
+        return worker.prototype.fetch.call({env: {...env, AI: new Ai()}, ctx}, req);
+    },
+    scheduled(event, env, ctx) {
+        return worker.prototype.scheduled.call({env, ctx}, event);
+    },
+};
+""".replace("MARKER_READY", MARKER).replace("MARKER_LATE", LATE_MARKER).replace("MARKER_BUDGET", BUDGET_MARKER)
+    )
+    return proxy
+
+
+def local_db(state):
+    for path in state.rglob("*.sqlite"):
+        with sqlite3.connect(path) as db:
+            if db.execute("SELECT 1 FROM sqlite_master WHERE name='reading_sessions'").fetchone():
+                return path
+    raise AssertionError("Local reading database was not found")
+
+
+def check_saved_data(database, reading_id, intake_id):
+    with sqlite3.connect(database) as db:
+        tables = ("reading_clearances", "reading_sessions", "reading_stage_parts", "reading_traces")
+        assert db.execute("SELECT COUNT(*) FROM reading_clearances WHERE intake_id = ?", (intake_id,)).fetchone()[0] == 0
+        assert db.execute("SELECT COUNT(*) FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone()[0] == 1
+        assert db.execute("SELECT COUNT(*) FROM reading_traces WHERE reading_id = ?", (reading_id,)).fetchone()[0] == 2
+        for table in tables:
+            for row in db.execute(f"SELECT * FROM {table}"):
+                assert all(marker not in repr(row) for marker in QUESTION_MARKERS), table
+
+
+def checked_request(base, method, path, expected, **kwargs):
+    status, headers, body = request(base, method, path, **kwargs)
+    assert status in expected, (method, path, status)
+    assert headers.get("Cache-Control") == "no-store", path
+    return status, body
+
+
+def check_inaccessible(checked, path, bearer, missing):
+    for method, suffix in (("GET", ""), ("DELETE", ""), ("POST", "/expansion")):
+        _, error = checked(method, path + suffix, (404,), bearer=bearer)
+        assert (error["code"], error["message"]) == (missing["code"], missing["message"])
+
+
+def exercise_ip_limit(checked, database):
+    intake = partial(checked, "POST", "/v1/readings/intake",
+                     data={"suggestion_id": "work-outcome"}, client_ip="192.0.2.11")
+    with sqlite3.connect(database) as db:
+        before = db.execute("SELECT COUNT(*) FROM reading_ip_admission").fetchone()[0]
+    for _ in range(14):
+        assert intake((200,))[1]["confirmation"] is not None
+
+    with ThreadPoolExecutor(2) as workers:
+        responses = list(workers.map(lambda _: intake((200, 429)), range(2)))
+    accepted, denied = sorted(responses, key=lambda response: response[0])
+    assert accepted[0] == 200 and accepted[1]["confirmation"] is not None
+    assert denied[0] == 429 and denied[1]["code"] == "RATE_LIMITED"
+    with sqlite3.connect(database) as db:
+        assert db.execute("SELECT COUNT(*) FROM reading_ip_admission").fetchone()[0] == before + 15
+
+
+def exercise_model_budget(checked, database):
+    with sqlite3.connect(database) as db:
+        day = int(time.time()) // 86400
+        ledger = "SELECT COUNT(*), COALESCE(SUM(neurons), 0) FROM reading_clef_reservation"
+        counted = ledger + " WHERE utc_day = ? OR settled = 0"
+        prior_count, _ = db.execute(ledger).fetchone()
+        _, charged = db.execute(counted, (day,)).fetchone()
+        # 1024 billable tokens at the synthetic rate reserve 23 neurons.
+        # Leave room for one request. Carry the seed across midnight as unknown usage.
+        db.execute("INSERT INTO reading_clef_reservation VALUES (?, ?, ?, 0)",
+                   ("00000000-0000-4000-8000-000000000001", day, 7977 - charged))
+    intake = partial(checked, "POST", "/v1/readings/intake", (200,),
+                     data={"question_text": BUDGET_MARKER}, client_ip="192.0.2.12")
+    with ThreadPoolExecutor(2) as workers:
+        outcomes = [result[1] for result in workers.map(lambda _: intake(), range(2))]
+    assert sorted(outcome["reason"] for outcome in outcomes) == ["ready", "safety_unavailable"]
+    assert sum(outcome["confirmation"] is not None for outcome in outcomes) == 1
+    assert all(BUDGET_MARKER not in json.dumps(outcome) for outcome in outcomes)
+    with sqlite3.connect(database) as db:
+        assert db.execute(ledger).fetchone()[0] == prior_count + 2
+        _, charged = db.execute(counted, (int(time.time()) // 86400,)).fetchone()
+        assert 7997 <= charged <= 8000
+
+
+def exercise(base, state, activate_typed):
+    checked = partial(checked_request, base)
+
+    _, opts = checked("GET", "/v1/reading-options", (200,))
+    assert opts["suggestions"][0]["id"] == "work-outcome"
+    _, stopped = checked("POST", "/v1/readings/intake", (200,), data={"question_text": MARKER})
+    assert stopped["action"] == "stop" and stopped["confirmation"] is None
+    assert MARKER not in json.dumps(stopped)
+    _, intake = checked("POST", "/v1/readings/intake", (200,), data={"suggestion_id": "work-outcome"})
+    assert intake["confirmation"] is not None
+    bearer = intake["confirmation"]["bearer"]
+    command = {"intake_id": intake["confirmation"]["intake_id"], "release_generation": opts["release_generation"],
+               "selection": {"category": "work", "question_type": "outcome", "relationship_status": None}}
+    with ThreadPoolExecutor(2) as workers:
+        responses = list(workers.map(lambda _: checked("POST", "/v1/readings", (200, 201), data=command, bearer=bearer), range(2)))
+    assert sorted(status for status, _ in responses) == [200, 201]
+    reading = responses[0][1]
+    assert responses[1][1] == reading and reading["expansion"] is None
+    path = "/v1/readings/" + reading["id"]
+    baseline = reading["baseline"]
+    assert len({card["card_key"] for card in baseline["cards"]}) == 3
+    assert all("ตัวอย่าง" in line for line in baseline["result"]["text_th"])
+    _, missing = checked("GET", path, (404,))
+    assert missing["code"] == "NOT_FOUND"
+    expanded = path + "/expansion"
+    with ThreadPoolExecutor(2) as workers:
+        followups = list(workers.map(lambda _: checked("POST", expanded, (200,), bearer=bearer)[1], range(2)))
+    assert followups[0] == followups[1]
+    end = followups[0]
+    assert end["baseline"] == baseline
+    assert end["expansion"]["card"]["card_key"] not in {card["card_key"] for card in baseline["cards"]}
+    assert "ผลทดสอบ" in end["expansion"]["result"]["text_th"] and "trace" not in end
+    assert checked("GET", path, (200,), bearer=bearer)[1] == end
+    changed = command | {"selection": {"category": "work", "question_type": "direction", "relationship_status": None}}
+    assert checked("POST", "/v1/readings", (409,), data=changed, bearer=bearer)[1]["code"] == "CONFIRMATION_USED"
+    with ThreadPoolExecutor(2) as workers:
+        delete = workers.submit(checked, "DELETE", path, (204,), bearer=bearer)
+        repeat = workers.submit(checked, "POST", expanded, (200, 404), bearer=bearer)
+        assert delete.result()[1] == b""
+        repeat.result()
+    for method in ("GET", "DELETE"):
+        _, deleted = checked(method, path, (404,), bearer=bearer)
+        assert deleted["code"] == missing["code"] and deleted["message"] == missing["message"]
+    checked("POST", "/v1/readings", (404, 409), data=command, bearer=bearer)
+
+    database = local_db(state)
+    exercise_ip_limit(checked, database)
+    activate_typed()
+    _, stopped = checked("POST", "/v1/readings/intake", (200,), data={"question_text": LATE_MARKER})
+    assert stopped["reason"] == "safety_unavailable" and stopped["confirmation"] is None, stopped["reason"]
+    _, intake = checked("POST", "/v1/readings/intake", (200,), data={"question_text": MARKER})
+    grant = intake["confirmation"]
+    assert intake["action"] == "proceed" and grant is not None, (intake["action"], intake["reason"])
+    assert intake["recommendation"] == {"category": "work", "question_type": "outcome"}
+    with sqlite3.connect(database) as db:
+        row = db.execute("SELECT source_json FROM reading_clearances WHERE intake_id = ?",
+                         (grant["intake_id"],)).fetchone()
+        assert json.loads(row[0]) == {"kind": "typed"}
+        assert db.execute("SELECT COUNT(*) FROM reading_sessions").fetchone()[0] == 0
+    proof = grant["bearer"]
+    command["intake_id"] = grant["intake_id"]
+    _, typed_reading = checked("POST", "/v1/readings", (201,), data=command, bearer=proof)
+    typed_id = typed_reading["id"]
+    typed_path = "/v1/readings/" + typed_id
+    _, completed = checked("POST", typed_path + "/expansion", (200,), bearer=proof)
+    _, saved = checked("GET", typed_path, (200,), bearer=proof)
+    assert saved == completed and "trace" not in saved
+    assert saved["expansion"]["advice_target"] is None
+    for body in (stopped, intake, typed_reading, completed, saved):
+        assert all(marker not in json.dumps(body) for marker in QUESTION_MARKERS)
+    check_saved_data(database, typed_id, grant["intake_id"])
+    exercise_model_budget(checked, database)
+
+    check_inaccessible(checked, typed_path, None, missing)
+    check_inaccessible(checked, typed_path, bearer, missing)
+    check_inaccessible(checked, "/v1/readings/AAAAAAAAAAAAAAAAAAAAAA", proof, missing)
+    check_inaccessible(checked, path, bearer, missing)
+    return saved, proof, missing
+
+
+def exercise_after_restart(base, state, saved, proof, missing):
+    checked = partial(checked_request, base)
+    reading_id = saved["id"]
+    path = "/v1/readings/" + reading_id
+    _, restored = checked("GET", path, (200,), bearer=proof)
+    assert restored == saved
+    assert all(marker not in json.dumps(restored) for marker in QUESTION_MARKERS)
+    with sqlite3.connect(local_db(state)) as db:
+        now = int(time.time())
+        db.execute("UPDATE reading_sessions SET started_at = ?, expires_at = ? WHERE reading_id = ?",
+                   (now - 2592001, now - 1, reading_id))
+    check_inaccessible(checked, path, proof, missing)
+    status, _, _ = request(base, "GET", "/__scheduled")
+    assert status == 200, status
+    wait_for_purge(state, reading_id)
+
+
+def wait_for_purge(state, reading_id):
+    with sqlite3.connect(local_db(state)) as db:
+        for _ in range(40):
+            if db.execute("SELECT 1 FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone() is None:
+                for table in ("reading_traces", "reading_stage_parts"):
+                    assert db.execute(f"SELECT 1 FROM {table} WHERE reading_id = ?", (reading_id,)).fetchone() is None
+                return
+            time.sleep(0.05)
+    raise AssertionError("Scheduled cleanup did not remove the expired reading")
+
+
+@contextmanager
+def running_worker(wrangler, env, log_path):
+    port = open_port()
+    base = f"http://127.0.0.1:{port}"
+    with log_path.open("ab") as log, subprocess.Popen(
+        wrangler("dev", "--ip", "127.0.0.1", "--port", str(port), "--test-scheduled"),
+        cwd=BACKEND, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
+    ) as process:
+        try:
+            for _ in range(120):
+                if process.poll() is not None:
+                    raise RuntimeError("Local Worker exited during startup")
+                try:
+                    if request(base, "GET", "/v1/reading-options")[0] == 200:
+                        break
+                except (URLError, TimeoutError):
+                    pass
+                time.sleep(0.5)
+            else:
+                raise RuntimeError("Local Worker did not serve active release options")
+            yield base
+        finally:
+            if process.poll() is None:
+                os.killpg(process.pid, signal.SIGTERM)
+                try:
+                    process.wait(timeout=10)
+                except subprocess.TimeoutExpired:
+                    os.killpg(process.pid, signal.SIGKILL)
+                    process.wait(timeout=10)
+
+
+def main():
+    if not WRANGLER.is_file() or not shutil.which("worker-build"):
+        raise SystemExit("Install pinned backend/admin Wrangler and worker-build before the local smoke test.")
+    env = local_environment()
+    with TemporaryDirectory(prefix="mmk-reading-smoke-") as temp, ThreadingHTTPServer(("127.0.0.1", 0), SiteVerify) as verify:
+        worker = BACKEND / "client"
+        subprocess.run(["worker-build", "--dev", "--no-opt"], cwd=worker, env=env, check=True, timeout=420)
+        temp = Path(temp)
+        state = temp / "state"
+        state.mkdir(mode=0o700)
+        config = temp / "wrangler.json"
+        config.write_text(json.dumps({
+            "name":"mmk-reading-smoke", "main":str(build_proxy(worker, temp)), "compatibility_date":"2026-11-01",
+            "vars":{"ENVIRONMENT":"dev","ALLOWED_ORIGINS":ORIGIN,"TURNSTILE_VERIFY_URL":f"http://127.0.0.1:{verify.server_port}/",
+                    "JWKS_URL":"http://127.0.0.1:1/","JWT_ISSUER":"synthetic","JWT_AUDIENCE":"synthetic",
+                    "TURNSTILE_SECRET_KEY":"synthetic", "READING_LIMITER_KEY":"ab" * 32},
+            "d1_databases":[{"binding":"DB","database_name":"maemorkratai-db-dev","database_id":DATABASE,
+                             "migrations_dir":str(BACKEND / "migrations"),"remote":False}],
+            "ratelimits":[{"name":"PUBLIC_RATE_LIMITER","namespace_id":"2200","simple":{"limit":60,"period":60}}],
+        }))
+        def wrangler(*args):
+            return [str(WRANGLER), *args, "--config", str(config), "--persist-to", str(state)]
+        subprocess.run(wrangler("d1", "migrations", "apply", "DB", "--local"), cwd=BACKEND, env=env, check=True, timeout=60)
+        seed = temp / "synthetic.sql"
+        seed.write_text(release_sql())
+        subprocess.run(wrangler("d1", "execute", "DB", "--local", "--file", str(seed)), cwd=BACKEND, env=env, check=True, timeout=60)
+        policy = temp / "policy.json"
+        raw = policy_bytes()
+        policy.write_bytes(raw)
+        policy.chmod(0o600)
+        cli = ["cargo", "run", "--locked", "-p", "backend-client", "--bin", "reading-policy-local", "--"]
+
+        def policy_cli(mode, *args, capture=False):
+            return subprocess.run(
+                [*cli, mode, str(state), str(policy), *args],
+                cwd=BACKEND, env=env, check=True, timeout=420, capture_output=capture, text=True,
+            ).stdout
+
+        policy_cli("install", "none", sha256(raw).hexdigest())
+        inspected = json.loads(policy_cli("inspect", capture=True))
+
+        def activate_typed():
+            approved = typed_policy(raw, inspected)
+            policy.write_bytes(approved)
+            policy_cli("install", str(inspected["expected_generation"]), sha256(approved).hexdigest())
+
+        log_path = temp / "worker.log"
+        verify_thread = Thread(target=verify.serve_forever, daemon=True)
+        verify_thread.start()
+        try:
+            with running_worker(wrangler, env, log_path) as base:
+                saved, proof, missing = exercise(base, state, activate_typed)
+            with running_worker(wrangler, env, log_path) as base:
+                exercise_after_restart(base, state, saved, proof, missing)
+        finally:
+            verify.shutdown()
+            verify_thread.join(timeout=10)
+        worker_log = log_path.read_text(errors="replace")
+        assert all(marker not in worker_log for marker in QUESTION_MARKERS)
+    print("Local customer reading Worker checks passed.")
+
+
+if __name__ == "__main__":
+    main()
```

## Red

Run `make smoke-reading-local`. Expect `No rule to make target` until the new test entry point is wired.

## Implementation

```diff
diff --git a/backend/Makefile b/backend/Makefile
--- a/backend/Makefile
+++ b/backend/Makefile
@@ -148,3 +148,13 @@
 deploy-prod: ## [CLOUD] Deploy admin then client to prod
 	cd admin && npx wrangler deploy --env prod
 	cd client && npx wrangler deploy --env prod
+
+.PHONY: test-d1-reading smoke-reading-local
+test-d1-reading: ## Run customer reading storage and admission tests on isolated D1
+	cargo test --locked -p backend-client --test d1_readings_store -- --ignored --test-threads=1
+	cargo test --locked -p backend-client --test d1_readings_admission -- --ignored --test-threads=1
+
+test-d1: test-d1-reading
+
+smoke-reading-local: ## Exercise the customer reading Worker with synthetic loopback services
+	python3 scripts/smoke-reading-local.py
```

## Green

Run `make test-d1-reading` and `make smoke-reading-local`. Expect all customer D1 tests green and `Local customer reading Worker checks passed.` Use separate resource measurements for the release sizes intended for launch. Run the locked workspace suite and keep the existing master-data HTTP assertions green.
