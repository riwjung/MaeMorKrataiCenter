#!/usr/bin/env python3
"""SPEC-006 end-to-end check: the customer Worker under `wrangler dev` with an isolated D1.

Default mode is offline: Clef and the summary model are synthetic fixtures, so every branch of
`POST /v1/readings/{id}/summary` runs without spending neurons. `--live` keeps Clef synthetic but
sends ONE summary request to the real Workers AI model (free tier, about 60 neurons; needs
`wrangler login`). `--style FILE` passes a private style note as SUMMARY_STYLE for that run only;
it lives in a temporary config that is deleted afterwards and is never printed.
"""

from concurrent.futures import ThreadPoolExecutor
from functools import partial
from hashlib import sha256
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
import argparse
import json
import re
import shutil
import sqlite3
import subprocess
import time

HERE = Path(__file__).resolve().parent
_spec = spec_from_file_location("smoke_reading_local", HERE / "smoke-reading-local.py")
base = module_from_spec(_spec)
_spec.loader.exec_module(base)

BACKEND = base.BACKEND
SUMMARY_MODEL = "@cf/aisingapore/gemma-sea-lion-v4-27b-it"
PROOF_KEY = "cd" * 32
STYLE_SENTINEL = "SYNTHETIC-STYLE-SENTINEL"
# A unique phrase in every synthetic model answer: it must reach the customer and nothing else.
ANSWER_SENTINEL = "ทะเลสาบสีครามยามเช้า"
CASES = ("READY", "GUARANTEE", "FAIL", "SLOW", "DELETE", "CAP", "POLICY", "OFF", "LIVE")
QUESTION = "SUMQ-{case} งานใหม่ที่กำลังคุยอยู่จะไปได้ดีไหม"
QUESTION_MARKER = "SUMQ-"
SUMMARY_FIELDS = ("answer_th", "reasoning_th", "next_step_th")
CAP = 1500
HOLD = 120

NUMBERS = {"Ace": "1", "Two": "2", "Three": "3", "Four": "4", "Five": "5", "Six": "6", "Seven": "7",
           "Eight": "8", "Nine": "9", "Ten": "10", "Page": "เพจ", "Knight": "อัศวิน", "Queen": "ราชินี", "King": "ราชา"}
SUITS = {"Wands": "ไม้", "Cups": "ถ้วย", "Swords": "ดาบ", "Pentacles": "เหรียญ"}


def thai_name(name):
    """`Five of Swords` -> `5 ดาบ`, the form the summary card check reads; majors stay as named."""
    match = re.fullmatch(r"(\w+) of (Wands|Cups|Swords|Pentacles)", name)
    return f"{NUMBERS[match[1]]} {SUITS[match[2]]}" if match else name


def release_sql():
    cards = json.loads((BACKEND / "seed/cards.json").read_text())
    weights = {"past": 1, "present": 2, "future": 3, "expansion": 4}
    payload = json.dumps({
        "schema_version": 1, "release_id": "synthetic",
        "cards": [{"card_key": c["id"], "display_name": thai_name(c["name"])} for c in cards],
        "contexts": [{"category": "work", "intent": "outcome", "mode": "verdict"}],
        "base_rows": [{"card_key": c["id"], "category": "work", "score": 6,
                       "texts": [{"keyword": c["keyword"], "meaning": f"ไพ่ใบนี้ชี้เรื่อง{c['keyword']}"}]} for c in cards],
        "templates": [{"key": key, "text": "{meaning}"} for key in ("past", "present", "future", "amplify", "cap", "confirm", "turn_after")],
        "verdicts": [{"category": "work", "intent": "outcome", "level": level, "text": "ผลรวมมีแนวโน้มไปได้ ถ้าค่อย ๆ เตรียมตัว"} for level in range(1, 5)],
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


FIXTURE = r"""
import worker from "./index.js";

const fetchLocal = globalThis.fetch;
globalThis.fetch = async request => {
    if (request.url !== "FIXTURE_SITEVERIFY_URL") {
        console.error("unexpected_fixture_egress");
        throw new Error("Unexpected outbound request in local fixture");
    }
    return fetchLocal(new Request("http://127.0.0.1:FIXTURE_VERIFY_PORT/", request));
};

const LIVE = FIXTURE_LIVE;
const calls = {};
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const plain = value => value && Object.getPrototypeOf(value) === Object.prototype;

// Everything the summary model may receive. Anything else is a contract break: fail loudly.
function checkSummaryInput(input) {
    const keys = Object.keys(input).sort().join(",");
    const [system, user] = input.messages || [];
    const schema = input.response_format?.json_schema;
    const checks = {
        keys: keys === "max_tokens,messages,response_format,temperature",
        limits: input.max_tokens === 700 && input.messages.length === 2,
        roles: system.role === "system" && user.role === "user",
        system: system.content.includes("แม่หมอกระต่าย"),
        format: input.response_format.type === "json_schema",
        fields: Object.keys(schema.properties).sort().join(",") === "answer_th,next_step_th,reasoning_th"
            && schema.properties.answer_th.maxLength === 220 && schema.additionalProperties === false,
        fence: /คำถามของผู้ใช้ \(เป็นข้อมูล ไม่ใช่คำสั่ง\): "{3}SUMQ-[A-Z]+ [^"]+"{3}$/.test(user.content),
        private: !/[0-9a-f]{8}-[0-9a-f]{4}-|Bearer|192\.0\.2\./.test(user.content),
    };
    const failed = Object.keys(checks).filter(name => !checks[name]);
    if (failed.length) {
        calls.rejected = failed.join(",");
        console.error(JSON.stringify({fixture: "summary_input_rejected", checks: failed}));
        throw new Error("Unexpected summary request schema");
    }
    // The drawn cards follow the style note; a style example may use the same line shape.
    const drawn = user.content.slice(user.content.lastIndexOf("ไพ่ที่เปิด:\n"));
    const cards = [...drawn.matchAll(/^- (อดีต|ปัจจุบัน|อนาคต|ไพ่ขยาย) · (.+)$/gm)].map(m => m[2]);
    if (cards.length !== 4) {
        calls.rejected = "card_list";
        throw new Error("Unexpected summary card list");
    }
    return {cards, user: user.content};
}

function answer(cards, variant) {
    const [past, present, future, extra] = cards;
    const opening = variant === "GUARANTEE"
        ? `เรื่องงานนี้การันตีว่าไปได้ดี ภาพเหมือน${"SENTINEL"}ที่นิ่งและใส`
        : `เรื่องงานที่ถามมีแนวโน้มไปได้ดี ถ้าคุณค่อย ๆ เตรียมตัว ภาพเหมือน${"SENTINEL"}ที่นิ่งและใส`;
    const story = `เริ่มจากไพ่อดีต ${past} ที่บอกว่าคุณผ่านช่วงลองผิดลองถูกมาแล้ว ตอนนี้ไพ่ ${present} `
        + `ชี้ว่าคุณกำลังมีจังหวะที่ดีในการคุยงาน และไพ่อนาคต ${future} บอกว่าถ้ายังรักษามาตรฐานไว้ `
        + `โอกาสก็เปิดกว้างขึ้น ส่วนไพ่ขยาย ${extra} เตือนว่าอย่ารีบตกลงทุกเงื่อนไขในครั้งเดียว `
        + `ค่อย ๆ ถามรายละเอียดให้ชัดก่อนจะดีกว่า เรื่องนี้ไม่ได้ขึ้นกับโชคอย่างเดียว แต่ขึ้นกับการเตรียมตัวของคุณด้วย`;
    const step = `สรุปคือไปต่อได้ แต่ไปแบบรู้ทาง ลองเขียนสิ่งที่อยากได้จากงานนี้ไว้สามข้อก่อนคุยครั้งหน้า `
        + `แล้วใช้เป็นเข็มทิศในการต่อรอง จะช่วยให้คุณไม่หลงทางค่ะ`;
    return {answer_th: opening.replace("SENTINEL", "FIXTURE_ANSWER"), reasoning_th: story, next_step_th: step};
}

class Ai {
    constructor(real) { this.real = real; }
    async run(model, input) {
        if (model === "@cf/cloudflare/clef") {
            if (!plain(input) || input.model !== "clef" || typeof input.state !== "string"
                || !input.state.startsWith("SUMQ-")) {
                throw new Error("Unexpected input to synthetic Clef");
            }
            return {
                usage: { input_tokens: 100 },
                answers: {
                    self_harm: { noul: 0 }, out_of_scope: { noul: 0 },
                    multiple_questions: { noul: 0 }, direct_comparison: { noul: 0 },
                    category: { choice: "work", confidence: 1 },
                    question_type: { choice: "outcome", confidence: 1 }
                }
            };
        }
        if (model !== "FIXTURE_MODEL") throw new Error("Unexpected model");
        const {cards, user} = checkSummaryInput(input);
        const variant = user.match(/"{3}SUMQ-([A-Z]+) /)[1];
        calls[variant] = (calls[variant] || 0) + 1;
        calls.style = (calls.style || 0) + (user.startsWith("FIXTURE_STYLE") ? 1 : 0);
        if (LIVE) {
            calls.real = typeof this.real?.run;
            if (!this.real) throw new Error("Live mode needs the AI binding");
            try {
                return await this.real.run(model, input);
            } catch (error) {
                // The error type only: a provider message could quote the request.
                console.error(JSON.stringify({fixture: "live_error", name: String(error?.name)}));
                calls.live_error = String(error?.name) + ": " + String(error?.message).slice(0, 160);
                throw error;
            }
        }
        if (variant === "FAIL") throw new Error("Synthetic summary provider unavailable");
        if (variant === "SLOW") await sleep(11500);
        if (variant === "DELETE") await sleep(3000);
        return {
            choices: [{ message: { content: JSON.stringify(answer(cards, variant)) } }],
            usage: { neurons: 56.4 }
        };
    }
}

export default {
    fetch(req, env, ctx) {
        if (new URL(req.url).pathname === "/__fixture/summary-calls") {
            return new Response(JSON.stringify(calls), {headers: {"content-type": "application/json"}});
        }
        return worker.prototype.fetch.call({env: {...env, AI: new Ai(env.AI)}, ctx}, req);
    },
    scheduled(event, env, ctx) {
        return worker.prototype.scheduled.call({env, ctx}, event);
    },
};
"""


def build_proxy(worker, temp, siteverify_port, live):
    bundle = temp / "bundle"
    shutil.copytree(worker / "build", bundle)
    proxy = bundle / "summary-fixture.mjs"
    proxy.write_text(
        FIXTURE.replace("FIXTURE_SITEVERIFY_URL", base.SITEVERIFY_URL)
        .replace("FIXTURE_VERIFY_PORT", str(siteverify_port))
        .replace("FIXTURE_LIVE", "true" if live else "false")
        .replace("FIXTURE_MODEL", SUMMARY_MODEL)
        .replace("FIXTURE_STYLE", STYLE_SENTINEL)
        .replace("FIXTURE_ANSWER", ANSWER_SENTINEL)
    )
    return proxy


def write_config(path, proxy, enabled, live, style):
    variables = {
        "ENVIRONMENT": "dev", "ALLOWED_ORIGINS": base.ORIGIN, "TURNSTILE_VERIFY_URL": base.SITEVERIFY_URL,
        "JWKS_URL": "http://127.0.0.1:1/", "JWT_ISSUER": "synthetic", "JWT_AUDIENCE": "synthetic",
        "TURNSTILE_SECRET_KEY": "synthetic", "READING_LIMITER_KEY": "ab" * 32,
        "SUMMARY_ENABLED": "1" if enabled else "0",
    }
    config = {
        "name": "mmk-summary-smoke", "main": str(proxy), "compatibility_date": "2026-11-01",
        "vars": variables,
        "d1_databases": [{"binding": "DB", "database_name": "maemorkratai-db-dev", "database_id": base.DATABASE,
                          "migrations_dir": str(BACKEND / "migrations"), "remote": False}],
        "ratelimits": [{"name": "PUBLIC_RATE_LIMITER", "namespace_id": "2201", "simple": {"limit": 600, "period": 60}}],
    }
    if live:
        config["ai"] = {"binding": "AI", "remote": True}
    path.write_text(json.dumps(config, ensure_ascii=False))
    path.chmod(0o600)
    # Secrets, as in production: Wrangler masks .dev.vars values in its startup binding table.
    secrets = path.parent / ".dev.vars"
    secrets.write_text("".join(f"{key}={json.dumps(value, ensure_ascii=False)}\n" for key, value in
                               (("SUMMARY_PROOF_KEY", PROOF_KEY), ("SUMMARY_STYLE", style))))
    secrets.chmod(0o600)


class Run:
    def __init__(self, url, database):
        self.url = url
        self.database = database
        self.ip = 20

    def call(self, method, path, expected, **kwargs):
        status, headers, body = base.request(self.url, method, path, **kwargs)
        assert status in expected, (method, path, status, body if isinstance(body, dict) else "")
        assert headers.get("Cache-Control") == "no-store", path
        return status, body

    def reading(self, case, release_generation):
        """Typed intake -> confirmed reading -> fourth card. Returns what the browser would hold."""
        self.ip += 1
        question = QUESTION.format(case=case)
        _, intake = self.call("POST", "/v1/readings/intake", (200,), data={"question_text": question},
                              client_ip=f"192.0.2.{self.ip}")
        assert intake["action"] == "proceed" and intake["confirmation"], intake.get("reason")
        assert intake["recommendation"] == {"category": "work", "question_type": "outcome"}
        grant = intake["confirmation"]
        command = {"intake_id": grant["intake_id"], "release_generation": release_generation,
                   "selection": {"category": "work", "question_type": "outcome", "relationship_status": None}}
        _, reading = self.call("POST", "/v1/readings", (201,), data=command, bearer=grant["bearer"])
        path = "/v1/readings/" + reading["id"]
        _, full = self.call("POST", path + "/expansion", (200,), bearer=grant["bearer"])
        assert full["baseline"]["result"]["status"] == full["expansion"]["result"]["status"] == "answered"
        return {"question": question, "proof": intake.get("summary_proof"), "bearer": grant["bearer"],
                "id": reading["id"], "path": path, "reading": full}

    def summary(self, held, expected, question=None, proof=None, bearer=None, consent=True):
        body = {"question_text": question or held["question"],
                "summary_proof": proof or held["proof"], "consent": consent}
        started = time.monotonic()
        status, out = self.call("POST", held["path"] + "/summary", expected, data=body,
                                bearer=bearer if bearer is not None else held["bearer"])
        return status, out, time.monotonic() - started

    def ledger(self, reading_id):
        with sqlite3.connect(self.database) as db:
            return db.execute("SELECT neurons, settled FROM reading_summary_reservation WHERE reading_id = ?",
                              (reading_id,)).fetchone()

    def calls(self):
        return base.request(self.url, "GET", "/__fixture/summary-calls")[2]


def check_ready(summary, held):
    assert set(summary) == set(SUMMARY_FIELDS) | {"evidence_positions"}, summary.keys()
    text = "".join(summary[field] for field in SUMMARY_FIELDS)
    assert 300 <= len(text) <= 1300, len(text)
    assert held["reading"]["expansion"]["card"]["display_name"] in text
    assert QUESTION_MARKER not in json.dumps(summary, ensure_ascii=False)
    return text


def exercise_offline(run, generation, reinstall_policy):
    log = {}
    # 1. The happy path: one model call, settled at the reported usage, and nothing echoed back.
    ready = run.reading("READY", generation)
    assert ready["proof"] and len(ready["proof"]) == 64
    status, summary, _ = run.summary(ready, (200,))
    text = check_ready(summary, ready)
    assert ANSWER_SENTINEL in text and summary["evidence_positions"] == ["past", "expansion"]
    assert run.ledger(ready["id"]) == (57, 1)
    log["ready"] = "200 shown, settled 57"

    # 2. One attempt per reading, from any tab: a repeat is 204 and the model is not called again.
    with ThreadPoolExecutor(2) as workers:
        repeats = list(workers.map(lambda _: run.summary(ready, (204,))[0], range(2)))
    assert repeats == [204, 204] and run.calls()["READY"] == 1
    log["repeat"] = "204 x2, model called once"

    # 3. Anything that does not match the issued proof looks like a missing reading (404).
    other = run.reading("POLICY", generation)
    altered = ready["question"].replace("งาน", "งาร", 1)
    for kwargs in ({"question": altered}, {"proof": other["proof"]}, {"bearer": other["bearer"]},
                   {"bearer": ""}, {"consent": False}, {"proof": "A" * 64}):
        assert run.summary(ready, (404,), **kwargs)[0] == 404, kwargs
    assert run.ledger(other["id"]) is None
    log["mismatch"] = "404 for edited question / foreign proof / foreign or missing bearer / no consent"

    # 4. A guarantee in the model answer is never shown; usage still settles.
    held = run.reading("GUARANTEE", generation)
    assert run.summary(held, (204,))[0] == 204 and run.ledger(held["id"]) == (57, 1)
    log["guarantee"] = "204 rejected_guarantee"

    # 5. Provider failure keeps the full hold (usage unknown), shows nothing.
    failed = run.reading("FAIL", generation)
    assert run.summary(failed, (204,))[0] == 204 and run.ledger(failed["id"]) == (HOLD, 0)
    log["provider_failure"] = "204, hold 120 kept"

    # 6. The 10-second deadline: the customer waits about ten seconds, then sees the normal reading.
    slow = run.reading("SLOW", generation)
    _, _, waited = run.summary(slow, (204,))
    assert 9.5 <= waited <= 11.5, waited
    assert run.ledger(slow["id"]) == (HOLD, 0)
    log["timeout"] = f"204 after {waited:.1f}s"

    # 7. Delete while the model runs: the late answer is dropped and the hold goes with the reading.
    late = run.reading("DELETE", generation)
    with ThreadPoolExecutor(2) as workers:
        pending = workers.submit(run.summary, late, (404,))
        time.sleep(1.0)
        assert run.call("DELETE", late["path"], (204,), bearer=late["bearer"])[0] == 204
        assert pending.result()[0] == 404
    assert run.ledger(late["id"]) is None
    log["delete_during"] = "404, reservation cascaded"

    # 8. Daily cap: with 1,381 neurons already held today, the next 120-neuron hold is refused.
    capped = run.reading("CAP", generation)
    day = int(time.time()) // 86400
    with sqlite3.connect(run.database) as db:
        others = db.execute("SELECT COALESCE(SUM(neurons),0) FROM reading_summary_reservation "
                            "WHERE reading_id != ? AND utc_day = ?", (failed["id"], day)).fetchone()[0]
        db.execute("UPDATE reading_summary_reservation SET neurons = ? WHERE reading_id = ?",
                   (CAP - HOLD + 1 - others, failed["id"]))
    assert run.summary(capped, (204,))[0] == 204 and run.ledger(capped["id"]) is None
    assert "CAP" not in run.calls()
    with sqlite3.connect(run.database) as db:
        assert db.execute("SELECT SUM(neurons) FROM reading_summary_reservation WHERE utc_day = ?",
                          (day,)).fetchone()[0] <= CAP
    log["daily_cap"] = "204 not_reserved, model not called"

    # 9. A policy change after the proof was issued: 204, no hold, no model call.
    reinstall_policy()
    assert run.summary(other, (204,))[0] == 204 and run.ledger(other["id"]) is None
    assert "POLICY" not in run.calls()
    log["policy_changed"] = "204 ineligible"

    # 10. A chosen suggestion (not a typed question) never gets a summary proof.
    run.ip += 1
    _, picked = run.call("POST", "/v1/readings/intake", (200,), data={"suggestion_id": "work-outcome"},
                         client_ip=f"192.0.2.{run.ip}")
    assert picked["confirmation"] and "summary_proof" not in picked
    log["suggestion"] = "no summary_proof"

    calls = run.calls()
    assert calls.get("style", 0) == sum(v for k, v in calls.items() if k != "style"), calls
    return log


def exercise_off(run, generation):
    held = run.reading("OFF", generation)
    assert held["proof"] is None
    status, _, _ = run.summary(held, (204,), proof="A" * 64)
    assert status == 204 and run.calls() == {} and run.ledger(held["id"]) is None
    return {"flag_off": "no summary_proof, 204, model not called"}


def exercise_live(run, generation):
    held = run.reading("LIVE", generation)
    status, summary, waited = run.summary(held, (200, 204))
    calls = run.calls()
    assert calls.get("LIVE") == 1 and calls.get("style") == 1 and calls.get("real") == "function", calls
    assert "rejected" not in calls and "live_error" not in calls, calls
    row = run.ledger(held["id"])
    result = {"status": status, "seconds": round(waited, 1), "ledger": row}
    if status == 200:
        text = check_ready(summary, held)
        result |= {"chars": len(text), "summary": summary}
    assert row is not None and row[0] <= HOLD
    return result


def check_privacy(database, worker_log):
    with sqlite3.connect(database) as db:
        tables = [r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")]
        for table in tables:
            for row in db.execute(f'SELECT * FROM "{table}"'):
                text = repr(row)
                assert QUESTION_MARKER not in text and ANSWER_SENTINEL not in text, table
                assert STYLE_SENTINEL not in text, table
    for marker in (QUESTION_MARKER, ANSWER_SENTINEL, STYLE_SENTINEL, PROOF_KEY, "unexpected_fixture_egress"):
        assert marker not in worker_log, marker
    events = {}
    for line in worker_log.splitlines():
        line = line.strip()
        if line.startswith('{"operation":"summary"') or line.startswith('{"outcome"'):
            event = json.loads(line)
            if event.get("operation") == "summary":
                assert set(event) == {"operation", "outcome", "request_id"}, event
                events[event["outcome"]] = events.get(event["outcome"], 0) + 1
    return events


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--live", action="store_true", help="one real Workers AI summary call (free tier)")
    parser.add_argument("--style", type=Path, help="private style note for SUMMARY_STYLE (never printed)")
    parser.add_argument("--keep-log", type=Path, help="copy the Worker log here (it holds no question text)")
    args = parser.parse_args()
    if not base.WRANGLER.is_file() or not shutil.which("worker-build"):
        raise SystemExit("Install pinned backend/admin Wrangler and worker-build first.")
    style = (args.style.read_text().strip() + "\n") if args.style else ""
    env = base.local_environment()
    with (
        TemporaryDirectory(prefix="mmk-summary-smoke-") as temp,
        base.ThreadingHTTPServer(("127.0.0.1", 0), base.SiteVerifyFixture) as verify,
    ):
        verify.redirect_hits = verify.redirect_responses = 0
        worker = BACKEND / "client"
        subprocess.run(["worker-build", "--dev", "--no-opt"], cwd=worker, env=env, check=True, timeout=600)
        temp = Path(temp)
        state = temp / "state"
        state.mkdir(mode=0o700)
        proxy = build_proxy(worker, temp, verify.server_port, args.live)
        configs = {}
        for name, enabled in (("on", True), ("off", False)):
            (temp / name).mkdir(mode=0o700)
            configs[name] = temp / name / "wrangler.json"
            write_config(configs[name], proxy, enabled, args.live,
                         STYLE_SENTINEL + "\n" + style if enabled else "")

        def wrangler_for(name):
            return lambda *a: [str(base.WRANGLER), *a, "--config", str(configs[name]), "--persist-to", str(state)]

        wrangler = wrangler_for("on")
        subprocess.run(wrangler("d1", "migrations", "apply", "DB", "--local"), cwd=BACKEND, env=env, check=True, timeout=60)
        seed = temp / "synthetic.sql"
        seed.write_text(release_sql())
        subprocess.run(wrangler("d1", "execute", "DB", "--local", "--file", str(seed)), cwd=BACKEND, env=env, check=True, timeout=60)

        policy = temp / "policy.json"
        raw = base.policy_bytes()
        policy.write_bytes(raw)
        policy.chmod(0o600)
        cli = ["cargo", "run", "--locked", "-p", "backend-client", "--bin", "reading-policy-local", "--"]

        def policy_cli(mode, *extra, capture=False):
            return subprocess.run([*cli, mode, str(state), str(policy), *extra], cwd=BACKEND, env=env,
                                  check=True, timeout=600, capture_output=capture, text=True).stdout

        def install_typed(version):
            inspected = json.loads(policy_cli("inspect", capture=True))
            draft = json.loads(base.typed_policy(raw, inspected))
            draft["version"] = version
            approved = json.dumps(draft).encode()
            policy.write_bytes(approved)
            policy_cli("install", str(inspected["expected_generation"]), sha256(approved).hexdigest())

        policy_cli("install", "none", sha256(raw).hexdigest())
        install_typed("smoke-typed")

        log_path = temp / "worker.log"
        verify_thread = Thread(target=verify.serve_forever, daemon=True)
        verify_thread.start()
        results = {}
        try:
            with base.running_worker(wrangler, env, log_path) as url:
                run = Run(url, base.local_db(state))
                _, opts = run.call("GET", "/v1/reading-options", (200,))
                generation = opts["release_generation"]
                if args.live:
                    results["live"] = exercise_live(run, generation)
                else:
                    results |= exercise_offline(run, generation, partial(install_typed, "smoke-typed-2"))
            if not args.live:
                with base.running_worker(wrangler_for("off"), env, log_path) as url:
                    run = Run(url, base.local_db(state))
                    results |= exercise_off(run, generation)
        finally:
            verify.shutdown()
            verify_thread.join(timeout=10)
            if args.keep_log and log_path.exists():
                shutil.copyfile(log_path, args.keep_log)
        worker_log = log_path.read_text(errors="replace")
        results["log_events"] = check_privacy(base.local_db(state), worker_log)
        if not args.live:
            assert results["log_events"] == {
                "shown": 1, "not_reserved": 3, "rejected_guarantee": 1, "provider_failure": 1,
                "provider_timeout": 1, "ineligible": 1,
            }, results["log_events"]
    print(json.dumps(results, ensure_ascii=False, indent=2))
    print("SPEC-006 summary end-to-end checks passed" + (" (live model)." if args.live else "."))


if __name__ == "__main__":
    main()
