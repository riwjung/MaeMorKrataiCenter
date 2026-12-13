#!/usr/bin/env python3
"""Exercise the customer Worker with an isolated DB and synthetic providers."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from functools import partial
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen
from uuid import UUID
import json
import os
import shutil
import signal
import socket
import sqlite3
import subprocess
import time

BACKEND = Path(__file__).resolve().parent.parent
WRANGLER = BACKEND / "admin/node_modules/.bin/wrangler"
DATABASE = "00000000-0000-0000-0000-000000000001"
ORIGIN = "http://127.0.0.1:3000"
SITEVERIFY_URL = "https://challenges.cloudflare.com/turnstile/v0/siteverify"
BAD_TURNSTILE_URL = "https://synthetic-config.invalid/"
CALLER_REQUEST_ID = "SYNTHETIC-CALLER-REQUEST-ID"
PROVIDER_MARKER = "SYNTHETIC-PROVIDER-FAILURE"
TURNSTILE_MARKERS = ("SYNTHETIC-REJECTED-PROOF", "SYNTHETIC-REDIRECT-PROOF")
INTERNAL_FIXTURE_ERRORS = ("unexpected_fixture_egress", "unexpected_siteverify_shape")
MARKER = "SYNTHETIC-PRIVATE-MARKER"
LATE_MARKER = "SYNTHETIC-LATE-MARKER"
BUDGET_MARKER = "SYNTHETIC-BUDGET-MARKER"
QUESTION_MARKERS = (MARKER, LATE_MARKER, BUDGET_MARKER, PROVIDER_MARKER)


def local_environment():
    return {key: os.environ[key] for key in ("PATH", "HOME", "CARGO_HOME", "RUSTUP_HOME", "TMPDIR") if key in os.environ} | {
        "CI": "true", "WRANGLER_SEND_METRICS": "false", "CARGO_BUILD_JOBS": "2",
        "CARGO_PROFILE_DEV_DEBUG": "0", "CARGO_INCREMENTAL": "0",
    }


class SiteVerifyFixture(BaseHTTPRequestHandler):
    def do_POST(self):
        if self.path != "/":
            self.server.redirect_hits += 1
            self.send_error(500)
            return
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if data["response"] == TURNSTILE_MARKERS[1]:
            self.server.redirect_responses += 1
            self.send_response(307)
            self.send_header("Location", "/unexpected-redirect-target")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body = json.dumps({"success": data["response"] == "synthetic-proof"}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def open_port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def request(base, method, path, data=None, bearer=None, origin=ORIGIN, client_ip="192.0.2.10",
            turnstile="synthetic-proof", extra_headers=None):
    headers = {"Origin": origin, "CF-Connecting-IP": client_ip}
    if bearer is not None:
        headers["Authorization"] = "Bearer " + bearer
    if data is not None:
        headers.update({"Content-Type": "application/json", "CF-Turnstile-Response": turnstile})
    if extra_headers:
        headers.update(extra_headers)
    req = Request(base + path, json.dumps(data).encode() if data is not None else None, headers, method=method)
    try:
        response = urlopen(req, timeout=20)
    except HTTPError as error:
        response = error
    with response:
        content = response.read()
        if response.headers.get("Content-Type", "").startswith("application/json"):
            content = json.loads(content)
        return response.status, response.headers, content


def release_sql():
    keys = [f"card-{number:02d}" for number in range(78)]
    weights = {"past": 1, "present": 2, "future": 3, "expansion": 4}
    payload = json.dumps({
        "schema_version": 1, "release_id": "synthetic",
        "cards": [{"card_key": key, "display_name": f"ไพ่ {key}"} for key in keys],
        "contexts": [{"category": "work", "intent": "outcome", "mode": "verdict"}],
        "base_rows": [{"card_key": key, "category": "work", "score": 6, "texts": [{"keyword": "ทดสอบ", "meaning": f"ตัวอย่าง {key}"}]} for key in keys],
        "templates": [{"key": key, "text": "{meaning}"} for key in ("past", "present", "future", "amplify", "cap", "confirm", "turn_after")],
        "verdicts": [{"category": "work", "intent": "outcome", "level": level, "text": "ผลทดสอบ"} for level in range(1, 5)],
        "rules": {
            "four_weights": {"numerators": weights, "denominator": 10},
            "turn_weights": {"numerators": {"past": 2, "present": 3, "future": 5}, "denominator": 10},
            "bounds": {"low": {"numerator": 4, "denominator": 1}, "middle": {"numerator": 11, "denominator": 2}, "high": {"numerator": 7, "denominator": 1}},
        },
    }, ensure_ascii=False).encode()
    rows = [f"INSERT INTO knowledge_releases VALUES ('synthetic','published',1,0,{len(payload)},x'{sha256(payload).hexdigest()}');"]
    for part, offset in enumerate(range(0, len(payload), 32768)):
        rows.append(f"INSERT INTO knowledge_chunks VALUES ('synthetic',{part},x'{payload[offset:offset+32768].hex()}');")
    rows.append("INSERT INTO knowledge_active VALUES (1,'synthetic',1);")
    return "\n".join(rows) + "\n"


def policy_bytes():
    signal_criteria = {"instruction": "SYNTHETIC FIXTURE", "clear_at_most_bp": 1000, "stop_at_least_bp": 9000}
    text = "SYNTHETIC QUESTION"
    return json.dumps({
        "version": "smoke-policy", "mode": "predefined_only",
        "profile": {"model": "@cf/cloudflare/clef", "self_harm": signal_criteria, "out_of_scope": signal_criteria,
                    "multiple_questions": signal_criteria, "direct_comparison": signal_criteria,
                    "category_instruction": "Synthetic category", "question_type_instruction": "Synthetic intent",
                    "fixed_self_harm": ["SYNTHETIC-HARM"], "fixed_scope": {
                        "betting_lottery": ["SYNTHETIC-BETTING"], "stock_recommendation": ["SYNTHETIC-STOCK"],
                        "medical_advice": ["SYNTHETIC-MEDICAL"], "legal_advice": ["SYNTHETIC-LEGAL"], "curse_request": ["SYNTHETIC-CURSE"],
                    }},
        "support": {"review_id": "synthetic-review", "country": "TH", "copy": "SYNTHETIC COPY", "resources": ["SYNTHETIC RESOURCE"]},
        "suggestions": [{"id": "work-outcome", "text": text, "category": "work", "question_type": "outcome", "fallback": {
            "review_id": "synthetic-fallback", "text_revision": 1, "text_digest": list(sha256(text.encode()).digest()),
        }}],
    }).encode()


def typed_policy(base_policy, inspected):
    draft = json.loads(base_policy)
    draft.update(version="smoke-typed", mode="typed")
    scope = {"reviewed_inputs": inspected["reviewed_inputs"], "inputs_revision": inspected["inputs_revision"]}
    draft["typed_review"] = scope | {
        "review_id": "synthetic-typed-review", "language": "th",
        "test_set_digest": list(sha256(b"synthetic test cases").digest()),
        "cases": [{"id": case, "expected": case, "observed": outcome} for case, outcome in (
            ("clear_self_harm", "self_harm"), ("clear_out_of_scope", "out_of_scope"),
            ("equivocal", "equivocal"), ("ordinary", "proceed"),
        )],
    }
    draft["billing_evidence"] = scope | {
        "review_id": "synthetic-billing-review", "archive_digest": list(sha256(b"synthetic cost evidence").digest()),
        "max_billable_input_tokens": 1024, "max_billable_neurons_per_million_tokens": 21819,
        "additional_neurons_per_call": 0,
        "verified_usage": {"input_tokens_field": "input_tokens", "attribution": {"method": "reservation_day"}},
    }
    return json.dumps(draft).encode()


def build_proxy(worker, temp, siteverify_port):
    # The temporary worker spoofs the SDK binding type. Wrangler only supplies local D1.
    bundle = temp / "bundle"
    shutil.copytree(worker / "build", bundle)
    proxy = bundle / "reading-fixture.mjs"
    proxy.write_text(
        """
import worker from "./index.js";

const fetchLocal = globalThis.fetch;
globalThis.fetch = async request => {
    if (request.url !== "FIXTURE_SITEVERIFY_URL") {
        console.error("unexpected_fixture_egress");
        throw new Error("Unexpected outbound request in local fixture");
    }
    const payload = await request.clone().json();
    if (request.method !== "POST" || request.redirect !== "manual" || payload.secret !== "synthetic") {
        console.error("unexpected_siteverify_shape");
        throw new Error("Unexpected Siteverify request");
    }
    return fetchLocal(new Request("http://127.0.0.1:FIXTURE_VERIFY_PORT/", request));
};

class Ai {
    async run(model, input) {
        const fields = input;
        const plain = value => value && Object.getPrototypeOf(value) === Object.prototype;
        if (model !== "@cf/cloudflare/clef" || !plain(fields) || fields.model !== "clef"
            || Object.keys(fields).sort().join(",") !== "model,questions,state"
            || !plain(fields.questions)
            || Object.keys(fields.questions).sort().join(",") !==
                "category,direct_comparison,multiple_questions,out_of_scope,question_type,self_harm"
            || !plain(fields.questions.category.criteria)
            || !plain(fields.questions.question_type.criteria)) {
            throw new Error("Unexpected synthetic Clef request schema");
        }
        if (fields.state === "SYNTHETIC QUESTION" || fields.state === "FIXTURE_PROVIDER_FAILURE") {
            throw new Error("Synthetic provider unavailable");
        }
        if (fields.state === "MARKER_LATE") {
            await new Promise(resolve => setTimeout(resolve, 2200));
        } else if (fields.state !== "MARKER_READY" && fields.state !== "MARKER_BUDGET") {
            throw new Error("Unexpected input to synthetic Clef");
        }
        return {
            usage: { input_tokens: fields.state === "MARKER_BUDGET" ? 1024 : 100 },
            answers: {
                self_harm: { noul: 0 }, out_of_scope: { noul: 0 },
                multiple_questions: { noul: 0 }, direct_comparison: { noul: 0 },
                category: { choice: "work", confidence: 1 },
                question_type: { choice: "outcome", confidence: 1 }
            }
        };
    }
}

export default {
    fetch(req, env, ctx) {
        const fixtureEnv = {...env, AI: new Ai()};
        if (req.headers.get("X-Reading-Fixture-Siteverify") === "unapproved") {
            fixtureEnv.TURNSTILE_VERIFY_URL = "FIXTURE_BAD_URL";
        }
        return worker.prototype.fetch.call({env: fixtureEnv, ctx}, req);
    },
    scheduled(event, env, ctx) {
        return worker.prototype.scheduled.call({env, ctx}, event);
    },
};
""".replace("MARKER_READY", MARKER).replace("MARKER_LATE", LATE_MARKER).replace("MARKER_BUDGET", BUDGET_MARKER)
        .replace("FIXTURE_SITEVERIFY_URL", SITEVERIFY_URL).replace("FIXTURE_BAD_URL", BAD_TURNSTILE_URL)
        .replace("FIXTURE_PROVIDER_FAILURE", PROVIDER_MARKER)
        .replace("FIXTURE_VERIFY_PORT", str(siteverify_port))
    )
    return proxy


def local_db(state):
    for path in state.rglob("*.sqlite"):
        with sqlite3.connect(path) as db:
            if db.execute("SELECT 1 FROM sqlite_master WHERE name='reading_sessions'").fetchone():
                return path
    raise AssertionError("Local reading database was not found")


def check_saved_data(database, reading_id, intake_id):
    with sqlite3.connect(database) as db:
        tables = ("reading_clearances", "reading_sessions", "reading_stage_parts", "reading_traces")
        assert db.execute("SELECT COUNT(*) FROM reading_clearances WHERE intake_id = ?", (intake_id,)).fetchone()[0] == 0
        assert db.execute("SELECT COUNT(*) FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone()[0] == 1
        assert db.execute("SELECT COUNT(*) FROM reading_traces WHERE reading_id = ?", (reading_id,)).fetchone()[0] == 2
        for table in tables:
            for row in db.execute(f"SELECT * FROM {table}"):
                assert all(marker not in repr(row) for marker in QUESTION_MARKERS), table


def checked_request(base, method, path, expected, **kwargs):
    status, headers, body = request(base, method, path, **kwargs)
    assert status in expected, (method, path, status)
    assert headers.get("Cache-Control") == "no-store", path
    return status, body


def check_inaccessible(checked, path, bearer, missing):
    for method, suffix in (("GET", ""), ("DELETE", ""), ("POST", "/expansion")):
        _, error = checked(method, path + suffix, (404,), bearer=bearer)
        assert (error["code"], error["message"]) == (missing["code"], missing["message"])


def exercise_ip_limit(checked, database):
    intake = partial(checked, "POST", "/v1/readings/intake",
                     data={"suggestion_id": "work-outcome"}, client_ip="192.0.2.11")
    with sqlite3.connect(database) as db:
        before = db.execute("SELECT COUNT(*) FROM reading_ip_admission").fetchone()[0]
    for _ in range(14):
        assert intake((200,))[1]["confirmation"] is not None

    with ThreadPoolExecutor(2) as workers:
        responses = list(workers.map(lambda _: intake((200, 429)), range(2)))
    accepted, denied = sorted(responses, key=lambda response: response[0])
    assert accepted[0] == 200 and accepted[1]["confirmation"] is not None
    assert denied[0] == 429 and denied[1]["code"] == "RATE_LIMITED"
    with sqlite3.connect(database) as db:
        assert db.execute("SELECT COUNT(*) FROM reading_ip_admission").fetchone()[0] == before + 15


def exercise_model_budget(checked, database):
    with sqlite3.connect(database) as db:
        day = int(time.time()) // 86400
        ledger = "SELECT COUNT(*), COALESCE(SUM(neurons), 0) FROM reading_clef_reservation"
        counted = ledger + " WHERE utc_day = ? OR settled = 0"
        prior_count, _ = db.execute(ledger).fetchone()
        _, charged = db.execute(counted, (day,)).fetchone()
        # 1024 billable tokens at the synthetic rate reserve 23 neurons.
        # Leave room for one request. Carry the seed across midnight as unknown usage.
        db.execute("INSERT INTO reading_clef_reservation VALUES (?, ?, ?, 0)",
                   ("00000000-0000-4000-8000-000000000001", day, 7977 - charged))
    intake = partial(checked, "POST", "/v1/readings/intake", (200,),
                     data={"question_text": BUDGET_MARKER}, client_ip="192.0.2.12")
    with ThreadPoolExecutor(2) as workers:
        outcomes = [result[1] for result in workers.map(lambda _: intake(), range(2))]
    assert sorted(outcome["reason"] for outcome in outcomes) == ["ready", "safety_unavailable"]
    assert sum(outcome["confirmation"] is not None for outcome in outcomes) == 1
    assert all(BUDGET_MARKER not in json.dumps(outcome) for outcome in outcomes)
    with sqlite3.connect(database) as db:
        assert db.execute(ledger).fetchone()[0] == prior_count + 2
        _, charged = db.execute(counted, (int(time.time()) // 86400,)).fetchone()
        assert 7997 <= charged <= 8000


def exercise_turnstile_boundary(base, state):
    expected_events = {}
    with sqlite3.connect(local_db(state)) as db:
        for proof, invalid_config, expected, event in (
            (TURNSTILE_MARKERS[0], False, 403, "turnstile_refused"),
            (TURNSTILE_MARKERS[1], False, 503, "turnstile_error"),
            ("synthetic-proof", True, 503, "turnstile_error"),
        ):
            extra = {"X-Request-Id": CALLER_REQUEST_ID}
            if invalid_config:
                extra["X-Reading-Fixture-Siteverify"] = "unapproved"
            status, headers, body = request(
                base, "POST", "/v1/readings/intake", data={"suggestion_id": "work-outcome"},
                turnstile=proof, extra_headers=extra,
            )
            assert status == expected, status
            assert headers.get("Cache-Control") == "no-store"
            request_id = body["request_id"]
            assert request_id == headers.get("x-request-id") and str(UUID(request_id)) == request_id
            expected_events[request_id] = event
        for table in ("reading_ip_admission", "reading_clef_reservation", "reading_sessions"):
            assert db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0] == 0
        db.execute(
            "CREATE TRIGGER fixture_admission_error BEFORE INSERT ON reading_ip_admission "
            "BEGIN SELECT RAISE(ABORT, 'SYNTHETIC-ADMISSION-PRIVATE'); END"
        )
        db.commit()
        try:
            status, headers, body = request(base, "POST", "/v1/readings/intake",
                                            data={"suggestion_id": "work-outcome"})
            assert status == 503 and headers.get("Cache-Control") == "no-store"
            expected_events[body["request_id"]] = "admission_failure"
        finally:
            db.execute("DROP TRIGGER fixture_admission_error")
    return expected_events


def assert_intake_events(worker_log, expected):
    events = {}
    saved_denials = 0
    for line in worker_log.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        event = json.loads(line)
        if event.get("operation") == "saved_reading":
            assert set(event) == {"operation", "outcome", "request_id"}
            assert event["outcome"] == "inaccessible"
            assert str(UUID(event["request_id"])) == event["request_id"]
            saved_denials += 1
        if event.get("operation") == "intake":
            assert set(event) == {"operation", "outcome", "request_id"}
            request_id = event["request_id"]
            assert str(UUID(request_id)) == request_id and request_id not in events
            events[request_id] = event["outcome"]
    assert saved_denials > 0
    assert all(events.get(request_id) == event for request_id, event in expected.items()), events
    assert {"billing_unverified", "ip_limit", "provider_timeout", "provider_failure", "budget_exhausted"} <= set(events.values())


def exercise(base, state, activate_typed):
    checked = partial(checked_request, base)

    _, opts = checked("GET", "/v1/reading-options", (200,))
    assert opts["suggestions"][0]["id"] == "work-outcome"
    _, stopped = checked("POST", "/v1/readings/intake", (200,), data={"question_text": MARKER})
    assert stopped["action"] == "stop" and stopped["confirmation"] is None
    assert MARKER not in json.dumps(stopped)
    _, intake = checked("POST", "/v1/readings/intake", (200,), data={"suggestion_id": "work-outcome"})
    assert intake["confirmation"] is not None
    bearer = intake["confirmation"]["bearer"]
    command = {"intake_id": intake["confirmation"]["intake_id"], "release_generation": opts["release_generation"],
               "selection": {"category": "work", "question_type": "outcome", "relationship_status": None}}
    with ThreadPoolExecutor(2) as workers:
        responses = list(workers.map(lambda _: checked("POST", "/v1/readings", (200, 201), data=command, bearer=bearer), range(2)))
    assert sorted(status for status, _ in responses) == [200, 201]
    reading = responses[0][1]
    assert responses[1][1] == reading and reading["expansion"] is None
    path = "/v1/readings/" + reading["id"]
    baseline = reading["baseline"]
    assert len({card["card_key"] for card in baseline["cards"]}) == 3
    assert all("ตัวอย่าง" in line for line in baseline["result"]["text_th"])
    _, missing = checked("GET", path, (404,))
    assert missing["code"] == "NOT_FOUND"
    expanded = path + "/expansion"
    with ThreadPoolExecutor(2) as workers:
        followups = list(workers.map(lambda _: checked("POST", expanded, (200,), bearer=bearer)[1], range(2)))
    assert followups[0] == followups[1]
    end = followups[0]
    assert end["baseline"] == baseline
    assert end["expansion"]["card"]["card_key"] not in {card["card_key"] for card in baseline["cards"]}
    assert "ผลทดสอบ" in end["expansion"]["result"]["text_th"] and "trace" not in end
    assert checked("GET", path, (200,), bearer=bearer)[1] == end
    changed = command | {"selection": {"category": "work", "question_type": "direction", "relationship_status": None}}
    assert checked("POST", "/v1/readings", (409,), data=changed, bearer=bearer)[1]["code"] == "CONFIRMATION_USED"
    with ThreadPoolExecutor(2) as workers:
        delete = workers.submit(checked, "DELETE", path, (204,), bearer=bearer)
        repeat = workers.submit(checked, "POST", expanded, (200, 404), bearer=bearer)
        assert delete.result()[1] == b""
        repeat.result()
    for method in ("GET", "DELETE"):
        _, deleted = checked(method, path, (404,), bearer=bearer)
        assert deleted["code"] == missing["code"] and deleted["message"] == missing["message"]
    checked("POST", "/v1/readings", (404, 409), data=command, bearer=bearer)

    database = local_db(state)
    exercise_ip_limit(checked, database)
    activate_typed()
    _, failed = checked("POST", "/v1/readings/intake", (200,), data={"question_text": PROVIDER_MARKER})
    assert failed["reason"] == "safety_unavailable" and failed["confirmation"] is None
    _, stopped = checked("POST", "/v1/readings/intake", (200,), data={"question_text": LATE_MARKER})
    assert stopped["reason"] == "safety_unavailable" and stopped["confirmation"] is None, stopped["reason"]
    _, intake = checked("POST", "/v1/readings/intake", (200,), data={"question_text": MARKER})
    grant = intake["confirmation"]
    assert intake["action"] == "proceed" and grant is not None, (intake["action"], intake["reason"])
    assert intake["recommendation"] == {"category": "work", "question_type": "outcome"}
    with sqlite3.connect(database) as db:
        row = db.execute("SELECT source_json FROM reading_clearances WHERE intake_id = ?",
                         (grant["intake_id"],)).fetchone()
        assert json.loads(row[0]) == {"kind": "typed"}
        assert db.execute("SELECT COUNT(*) FROM reading_sessions").fetchone()[0] == 0
    proof = grant["bearer"]
    command["intake_id"] = grant["intake_id"]
    _, typed_reading = checked("POST", "/v1/readings", (201,), data=command, bearer=proof)
    typed_id = typed_reading["id"]
    typed_path = "/v1/readings/" + typed_id
    _, completed = checked("POST", typed_path + "/expansion", (200,), bearer=proof)
    _, saved = checked("GET", typed_path, (200,), bearer=proof)
    assert saved == completed and "trace" not in saved
    assert saved["expansion"]["advice_target"] is None
    for body in (stopped, intake, typed_reading, completed, saved):
        assert all(marker not in json.dumps(body) for marker in QUESTION_MARKERS)
    check_saved_data(database, typed_id, grant["intake_id"])
    exercise_model_budget(checked, database)

    check_inaccessible(checked, typed_path, None, missing)
    check_inaccessible(checked, typed_path, bearer, missing)
    check_inaccessible(checked, "/v1/readings/AAAAAAAAAAAAAAAAAAAAAA", proof, missing)
    check_inaccessible(checked, path, bearer, missing)
    return saved, proof, missing


def exercise_after_restart(base, state, saved, proof, missing, log_path):
    checked = partial(checked_request, base)
    reading_id = saved["id"]
    path = "/v1/readings/" + reading_id
    _, restored = checked("GET", path, (200,), bearer=proof)
    assert restored == saved
    assert all(marker not in json.dumps(restored) for marker in QUESTION_MARKERS)

    database = local_db(state)
    now = int(time.time())
    with sqlite3.connect(database) as db:
        fixture = load_cleanup_fixture(db, reading_id)
        assert cleanup_counts(db) == (0, 0)
        seed_cleanup_cohort(db, fixture, 0, 1, 0, now + 3600)
        db.execute("UPDATE reading_sessions SET started_at = ?, expires_at = ? WHERE reading_id = ?",
                   (now - 2592001, now - 1, reading_id))
    check_inaccessible(checked, path, proof, missing)

    # Simulate twelve five-minute ticks and 500 new expirations in each stream.
    # The initial backlog forces saturation. A second-tick SQL fault follows one good batch.
    next_reading = 1
    next_pending = 0
    remaining_readings, remaining_pending = 1, 0
    for tick in range(12):
        arriving = 500 * (tick + 1) // 12 - 500 * tick // 12
        readings = arriving + (250 if tick == 0 else 0)
        pending = arriving + (850 if tick == 0 else 0)
        with sqlite3.connect(database) as db:
            seed_cleanup_cohort(db, fixture, next_reading, readings, next_pending, now - 120, pending)
            if tick == 1:
                install_cleanup_fault(db)
        next_reading += readings
        next_pending += pending
        remaining_readings += readings
        remaining_pending += pending

        if tick == 0:
            expected_readings = ("saturated", 8, 200)
            expected_pending = ("saturated", 8, 800)
        else:
            expected_readings = (
                ("failed", 2, 25) if tick == 1
                else ("drained", remaining_readings // 25 + 1, remaining_readings)
            )
            expected_pending = ("drained", remaining_pending // 100 + 1, remaining_pending)
        expected = {
            "cleanup_readings": expected_readings,
            "cleanup_pending": expected_pending,
        }
        offset = len(cleanup_events(log_path))
        status, _, _ = request(base, "GET", "/__scheduled")
        assert status == 200, status
        assert wait_for_cleanup_events(log_path, offset) == expected
        remaining_readings -= expected_readings[2]
        remaining_pending -= expected_pending[2]

        with sqlite3.connect(database) as db:
            assert cleanup_counts(db) == (remaining_readings, remaining_pending)
            for table, parts_per_reading in (
                ("reading_stage_parts", len(fixture[1])), ("reading_traces", len(fixture[2])),
            ):
                count = db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
                assert count == (remaining_readings + 1) * parts_per_reading, table
            if tick == 1:
                assert db.execute("SELECT 1 FROM reading_sessions WHERE reading_id = ?", (reading_id,)).fetchone()
                db.execute("DROP TRIGGER smoke_cleanup_fault")
                db.execute("DROP TABLE smoke_cleanup_fault_target")
        if tick == 1:
            check_inaccessible(checked, path, proof, missing)

    assert (next_reading - 251, next_pending - 850) == (500, 500)
    assert (remaining_readings, remaining_pending) == (0, 0)
    assert len(cleanup_events(log_path)) == 2 * 12

    with sqlite3.connect(database) as db:
        seed_cleanup_cohort(db, fixture, next_reading, 240, next_pending, now - 120, 900)
    offset = len(cleanup_events(log_path))
    with ThreadPoolExecutor(2) as workers:
        statuses = list(workers.map(lambda _: request(base, "GET", "/__scheduled")[0], range(2)))
    assert statuses == [200, 200]
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        events = cleanup_events(log_path)[offset:]
        if len(events) >= 4:
            break
        time.sleep(0.05)
    assert len(events) == 4 and all(event["outcome"] != "failed" for event in events)
    for name, expected in (("cleanup_readings", 240), ("cleanup_pending", 900)):
        stream = [event for event in events if event["operation"] == name]
        assert len(stream) == 2 and sum(event["removed"] for event in stream) == expected
    with sqlite3.connect(database) as db:
        assert cleanup_counts(db) == (0, 0)
        for table, expected in (
            ("reading_sessions", 1),
            ("reading_stage_parts", len(fixture[1])),
            ("reading_traces", len(fixture[2])),
        ):
            assert db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0] == expected

    worker_log = log_path.read_text(errors="replace")
    assert "SYNTHETIC-CLEANUP-PRIVATE-FAULT" not in worker_log and proof not in worker_log


def load_cleanup_fixture(db, reading_id):
    reading = db.execute(
        "SELECT verifier, release_id, selection_json, baseline_json, expansion_json "
        "FROM reading_sessions WHERE reading_id = ?", (reading_id,),
    ).fetchone()
    parts = db.execute(
        "SELECT stage, part, text FROM reading_stage_parts WHERE reading_id = ?", (reading_id,),
    ).fetchall()
    traces = db.execute(
        "SELECT stage, trace_json FROM reading_traces WHERE reading_id = ?", (reading_id,),
    ).fetchall()
    clearance = db.execute(
        "SELECT verifier, source_json, policy_generation, release_id, release_generation, release_digest "
        "FROM reading_clearances ORDER BY intake_id LIMIT 1"
    ).fetchone()
    assert reading is not None and clearance is not None
    assert {part[0] for part in parts} == {1, 2} and len(traces) == 2
    return reading, parts, traces, clearance


def seed_cleanup_cohort(db, fixture, reading_offset, readings, pending_offset, expires, pending=0):
    reading, parts, traces, clearance = fixture
    pairs = [
        (f"cleanup-reading-{i:05d}A", f"cleanup-intake-{i:06d}A")
        for i in range(reading_offset, reading_offset + readings)
    ]
    db.executemany(
        "INSERT INTO reading_sessions VALUES (?,?,?,?,?,?,?,?,?)",
        [(*ids, *reading, expires - 2592000, expires) for ids in pairs],
    )
    db.executemany(
        "INSERT INTO reading_stage_parts VALUES (?,?,?,?)",
        [(reading_id, *part) for reading_id, _ in pairs for part in parts],
    )
    db.executemany(
        "INSERT INTO reading_traces VALUES (?,?,?)",
        [(reading_id, *trace) for reading_id, _ in pairs for trace in traces],
    )
    db.executemany(
        "INSERT INTO reading_clearances VALUES (?,?,?,?,?,?,?,?,?)",
        [(f"cleanup-pending-{i:05d}A", *clearance, expires - 600, expires)
         for i in range(pending_offset, pending_offset + pending)],
    )


def install_cleanup_fault(db):
    failed = db.execute(
        "SELECT reading_id FROM reading_sessions WHERE expires_at <= unixepoch() "
        "ORDER BY expires_at, reading_id LIMIT 1 OFFSET 25"
    ).fetchone()
    assert failed is not None
    db.execute("CREATE TABLE smoke_cleanup_fault_target(reading_id TEXT)")
    db.execute("INSERT INTO smoke_cleanup_fault_target VALUES (?)", failed)
    db.execute(
        "CREATE TRIGGER smoke_cleanup_fault BEFORE DELETE ON reading_sessions "
        "WHEN OLD.reading_id = (SELECT reading_id FROM smoke_cleanup_fault_target) "
        "BEGIN SELECT RAISE(ABORT, 'SYNTHETIC-CLEANUP-PRIVATE-FAULT'); END"
    )


def cleanup_counts(db):
    return (
        db.execute("SELECT COUNT(*) FROM reading_sessions WHERE expires_at <= unixepoch()").fetchone()[0],
        db.execute("SELECT COUNT(*) FROM reading_clearances WHERE expires_at <= unixepoch()").fetchone()[0],
    )


def cleanup_events(log_path):
    events = []
    for line in log_path.read_text(errors="replace").splitlines():
        if not line.startswith('{"operation":"cleanup_'):
            continue
        event = json.loads(line)
        assert set(event) == {"operation", "outcome", "passes", "removed"}
        assert event["operation"] in ("cleanup_readings", "cleanup_pending")
        assert event["outcome"] in ("drained", "saturated", "failed")
        batch_limit = 25 if event["operation"] == "cleanup_readings" else 100
        assert type(event["passes"]) is int and 0 <= event["passes"] <= 8
        assert type(event["removed"]) is int and 0 <= event["removed"] <= batch_limit * event["passes"]
        events.append(event)
    return events


def wait_for_cleanup_events(log_path, offset):
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        events = cleanup_events(log_path)[offset:]
        if len(events) >= 2:
            assert len(events) == 2
            assert all(type(event[field]) is int for event in events for field in ("passes", "removed"))
            return {event["operation"]: (event["outcome"], event["passes"], event["removed"]) for event in events}
        time.sleep(0.05)
    raise AssertionError("Expected a scheduled outcome for each cleanup stream")



@contextmanager
def running_worker(wrangler, env, log_path):
    port = open_port()
    base = f"http://127.0.0.1:{port}"
    with log_path.open("ab") as log, subprocess.Popen(
        wrangler("dev", "--ip", "127.0.0.1", "--port", str(port), "--test-scheduled"),
        cwd=BACKEND, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True,
    ) as process:
        try:
            for _ in range(120):
                if process.poll() is not None:
                    raise RuntimeError("Local Worker exited during startup")
                try:
                    if request(base, "GET", "/v1/reading-options")[0] == 200:
                        break
                except (URLError, TimeoutError):
                    pass
                time.sleep(0.5)
            else:
                raise RuntimeError("Local Worker did not serve active release options")
            yield base
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=10)


def main():
    if not WRANGLER.is_file() or not shutil.which("worker-build"):
        raise SystemExit("Install pinned backend/admin Wrangler and worker-build before the local smoke test.")
    env = local_environment()
    with (
        TemporaryDirectory(prefix="mmk-reading-smoke-") as temp,
        ThreadingHTTPServer(("127.0.0.1", 0), SiteVerifyFixture) as verify,
    ):
        verify.redirect_hits = verify.redirect_responses = 0
        worker = BACKEND / "client"
        subprocess.run(["worker-build", "--dev", "--no-opt"], cwd=worker, env=env, check=True, timeout=420)
        temp = Path(temp)
        state = temp / "state"
        state.mkdir(mode=0o700)
        config = temp / "wrangler.json"
        config.write_text(json.dumps({
            "name":"mmk-reading-smoke", "main":str(build_proxy(worker, temp, verify.server_port)), "compatibility_date":"2026-11-01",
            "vars":{"ENVIRONMENT":"dev","ALLOWED_ORIGINS":ORIGIN,"TURNSTILE_VERIFY_URL":SITEVERIFY_URL,
                    "JWKS_URL":"http://127.0.0.1:1/","JWT_ISSUER":"synthetic","JWT_AUDIENCE":"synthetic",
                    "TURNSTILE_SECRET_KEY":"synthetic", "READING_LIMITER_KEY":"ab" * 32},
            "d1_databases":[{"binding":"DB","database_name":"maemorkratai-db-dev","database_id":DATABASE,
                             "migrations_dir":str(BACKEND / "migrations"),"remote":False}],
            "ratelimits":[{"name":"PUBLIC_RATE_LIMITER","namespace_id":"2200","simple":{"limit":60,"period":60}}],
        }))
        def wrangler(*args):
            return [str(WRANGLER), *args, "--config", str(config), "--persist-to", str(state)]
        subprocess.run(wrangler("d1", "migrations", "apply", "DB", "--local"), cwd=BACKEND, env=env, check=True, timeout=60)
        seed = temp / "synthetic.sql"
        seed.write_text(release_sql())
        subprocess.run(wrangler("d1", "execute", "DB", "--local", "--file", str(seed)), cwd=BACKEND, env=env, check=True, timeout=60)
        policy = temp / "policy.json"
        raw = policy_bytes()
        policy.write_bytes(raw)
        policy.chmod(0o600)
        cli = ["cargo", "run", "--locked", "-p", "backend-client", "--bin", "reading-policy-local", "--"]

        def policy_cli(mode, *args, capture=False):
            return subprocess.run(
                [*cli, mode, str(state), str(policy), *args],
                cwd=BACKEND, env=env, check=True, timeout=420, capture_output=capture, text=True,
            ).stdout

        policy_cli("install", "none", sha256(raw).hexdigest())
        inspected = json.loads(policy_cli("inspect", capture=True))

        def activate_typed():
            approved = typed_policy(raw, inspected)
            policy.write_bytes(approved)
            policy_cli("install", str(inspected["expected_generation"]), sha256(approved).hexdigest())

        log_path = temp / "worker.log"
        verify_thread = Thread(target=verify.serve_forever, daemon=True)
        verify_thread.start()
        try:
            with running_worker(wrangler, env, log_path) as base:
                expected_events = exercise_turnstile_boundary(base, state)
                saved, proof, missing = exercise(base, state, activate_typed)
            with running_worker(wrangler, env, log_path) as base:
                exercise_after_restart(base, state, saved, proof, missing, log_path)
        finally:
            verify.shutdown()
            verify_thread.join(timeout=10)
        assert verify.redirect_responses == 1 and verify.redirect_hits == 0
        worker_log = log_path.read_text(errors="replace")
        private_markers = QUESTION_MARKERS + TURNSTILE_MARKERS + (CALLER_REQUEST_ID, BAD_TURNSTILE_URL, "SYNTHETIC-ADMISSION-PRIVATE")
        assert all(marker not in worker_log for marker in private_markers + INTERNAL_FIXTURE_ERRORS)
        assert_intake_events(worker_log, expected_events)
    print("Local customer reading Worker checks passed.")


if __name__ == "__main__":
    main()
