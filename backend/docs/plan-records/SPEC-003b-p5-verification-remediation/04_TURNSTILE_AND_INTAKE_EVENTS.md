---
model: sonnet
effort: medium
---

# Guard Siteverify and record bounded intake events

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Apply the test patch. The policy test accepts only the exact official endpoint. The intake test distinguishes events that share the public outcome. Both use existing fixtures. [Siteverify](https://developers.cloudflare.com/turnstile/get-started/server-side-validation/)

```diff
diff --git a/client/src/security/turnstile.rs b/client/src/security/turnstile.rs
index de68ad6..88b4629 100644
--- a/client/src/security/turnstile.rs
+++ b/client/src/security/turnstile.rs
@@ -265,3 +265,28 @@ mod tests {
         });
     }
 }
+
+#[cfg(test)]
+mod endpoint_tests {
+    use super::*;
+
+    #[test]
+    fn official_siteverify_is_the_only_deployed_destination() {
+        assert_eq!(
+            approved_siteverify_url(SITEVERIFY_URL).unwrap(),
+            SITEVERIFY_URL
+        );
+        for destination in [
+            "http://challenges.cloudflare.com/turnstile/v0/siteverify",
+            "https://unapproved.invalid/turnstile/v0/siteverify",
+            "https://challenges.cloudflare.com/other",
+            "https://challenges.cloudflare.com:443/turnstile/v0/siteverify",
+            "https://fixture@challenges.cloudflare.com/turnstile/v0/siteverify",
+            "https://challenges.cloudflare.com/turnstile/v0/siteverify?fixture=1",
+            "https://challenges.cloudflare.com/turnstile/v0/siteverify#fixture",
+            "http://127.0.0.1:1234/",
+        ] {
+            assert!(approved_siteverify_url(destination).is_err());
+        }
+    }
+}
diff --git a/client/src/readings/intake/service/tests.rs b/client/src/readings/intake/service/tests.rs
index 64052a2..ccf07c9 100644
--- a/client/src/readings/intake/service/tests.rs
+++ b/client/src/readings/intake/service/tests.rs
@@ -1,4 +1,5 @@
 use super::*;
+use crate::reading_event::ReadingEvent;
 use crate::readings::intake::options::tests::active;
 use crate::readings::intake::policy::tests::{billing, draft, install, typed};
 use crate::readings::intake::providers::tests::block_on_ready;
@@ -389,3 +390,41 @@ fn predefined_only_fallback_requires_separate_exact_approval() {
         );
     }
 }
+
+#[test]
+fn typed_intake_distinguishes_operational_events_with_the_same_public_outcome() {
+    for (room, provider, expected, calls) in [
+        (
+            Err(AdmissionError),
+            Ok(cleared()),
+            ReadingEvent::AdmissionFailure,
+            0,
+        ),
+        (
+            Ok(true),
+            Err(ClefError::Unavailable),
+            ReadingEvent::ProviderFailure,
+            1,
+        ),
+        (
+            Ok(true),
+            Err(ClefError::Deadline),
+            ReadingEvent::ProviderTimeout,
+            1,
+        ),
+    ] {
+        let mut fixture = Fixture::new(Some(typed_policy(true)));
+        fixture.has_room = room;
+        fixture.result = provider;
+        let (fixture, service) = fixture.service();
+        let events = Mutex::new(Vec::new());
+        let result = block_on_ready(service.screen_with_events(request(), &|event| {
+            events.lock().unwrap().push(event);
+        }))
+        .unwrap();
+        assert_eq!(result.reason, IntakeReason::SafetyUnavailable);
+        assert!(result.confirmation.is_none());
+        assert_eq!(fixture.model_calls.load(Relaxed), calls);
+        assert_eq!(events.into_inner().unwrap(), [expected]);
+    }
+}
```

## Red

Run `cargo test --locked -p backend-client --lib`. Expect missing `approved_siteverify_url`, `SITEVERIFY_URL` and `screen_with_events`.

## Implementation

```diff
diff --git a/client/src/security/turnstile.rs b/client/src/security/turnstile.rs
index 88b4629..f6a0215 100644
--- a/client/src/security/turnstile.rs
+++ b/client/src/security/turnstile.rs
@@ -32,6 +32,20 @@ pub trait TurnstileTransport: Send + Sync {
     ) -> Result<TurnstileSiteVerifyResponse, ClientError>;
 }
 
+#[cfg(any(target_arch = "wasm32", test))]
+const SITEVERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";
+
+#[cfg(any(target_arch = "wasm32", test))]
+fn approved_siteverify_url(configured: &str) -> Result<&'static str, ClientError> {
+    if configured == SITEVERIFY_URL {
+        Ok(SITEVERIFY_URL)
+    } else {
+        Err(ClientError::service_unavailable(
+            "Turnstile verification destination is not approved",
+        ))
+    }
+}
+
 pub struct WorkerTurnstileTransport;
 
 #[cfg(target_arch = "wasm32")]
@@ -45,6 +59,7 @@ impl TurnstileTransport for WorkerTurnstileTransport {
         use wasm_bindgen::JsValue;
         use worker::send::SendFuture;
 
+        let verify_url = approved_siteverify_url(verify_url)?;
         let body_json = serde_json::to_string(&payload)
             .map_err(|_| ClientError::internal("failed to serialize Turnstile payload"))?;
         let headers = worker::Headers::new();
@@ -55,6 +70,7 @@ impl TurnstileTransport for WorkerTurnstileTransport {
         let mut init = worker::RequestInit::new();
         init.with_method(worker::Method::Post)
             .with_headers(headers)
+            .with_redirect(worker::RequestRedirect::Manual)
             .with_body(Some(JsValue::from_str(&body_json)));
 
         let req = worker::Request::new_with_init(verify_url, &init)
diff --git a/client/src/readings/intake/service.rs b/client/src/readings/intake/service.rs
index beedaab..c957d0d 100644
--- a/client/src/readings/intake/service.rs
+++ b/client/src/readings/intake/service.rs
@@ -1,10 +1,11 @@
 use super::{
-    build_options, evaluate_safety, reading_options, recommend, resolve, source_input, ClefInput,
-    ClefPort, ClefReservation, InputIssue, IntakeAdmission, IntakeTurnstile, KnownClefCharge,
-    NeuronBound, PolicyMode, Question, ReadingOptions, SafetyOutcome, TurnstileError,
-    ValidatedPolicy,
+    build_options, evaluate_safety, reading_options, recommend, resolve, source_input, ClefError,
+    ClefInput, ClefPort, ClefReservation, InputIssue, IntakeAdmission, IntakeTurnstile,
+    KnownClefCharge, NeuronBound, PolicyMode, Question, ReadingOptions, SafetyOutcome,
+    TurnstileError, ValidatedPolicy,
 };
 use crate::ports::Clock;
+use crate::reading_event::ReadingEvent;
 use crate::readings::store::{
     ActiveRelease, IssuedScreening, NewScreening, PolicyRecord, ReadingStore, ScreenedSource,
     StoreError,
@@ -135,6 +136,14 @@ impl IntakeService {
     }
 
     pub async fn screen(&self, request: ScreenRequest) -> Result<IntakeOutcome, IntakeError> {
+        self.screen_with_events(request, &|_| {}).await
+    }
+
+    pub(crate) async fn screen_with_events(
+        &self,
+        request: ScreenRequest,
+        emit: &(impl Fn(ReadingEvent) + Sync),
+    ) -> Result<IntakeOutcome, IntakeError> {
         let active = self.active().await?;
         let input = match source_input(
             request.suggestion_id.as_deref(),
@@ -162,26 +171,43 @@ impl IntakeService {
             .verify(request.turnstile_proof.as_deref(), request.client_ip)
             .await
             .map_err(|error| match error {
-                TurnstileError::Rejected => IntakeError::TurnstileRejected,
-                TurnstileError::Unavailable => IntakeError::Unavailable,
+                TurnstileError::Rejected => {
+                    emit(ReadingEvent::TurnstileRefused);
+                    IntakeError::TurnstileRejected
+                }
+                TurnstileError::Unavailable => {
+                    emit(ReadingEvent::TurnstileError);
+                    IntakeError::Unavailable
+                }
             })?;
         if !self
             .admission
             .admit_ip(request.client_ip)
             .await
-            .map_err(|_| IntakeError::Unavailable)?
+            .map_err(|_| {
+                emit(ReadingEvent::AdmissionFailure);
+                IntakeError::Unavailable
+            })?
         {
+            emit(ReadingEvent::IpLimit);
             return Err(IntakeError::RateLimited);
         }
 
-        let (result, settlement) = self.infer(&question, &policy).await;
+        let (result, settlement) = self.infer(&question, &policy, emit).await;
         let outcome = rejection(
             evaluate_safety(policy.profile(), &question, result.as_ref()),
             &policy,
         );
         let completed_at = self.clock.now_secs();
         if let Some((reservation, charge)) = settlement {
-            let _ = self.admission.settle_clef(reservation, charge).await;
+            if self
+                .admission
+                .settle_clef(reservation, charge)
+                .await
+                .is_err()
+            {
+                emit(ReadingEvent::AdmissionFailure);
+            }
         }
         if let Some(outcome) = outcome {
             return Ok(outcome);
@@ -259,20 +285,37 @@ impl IntakeService {
         &self,
         question: &Question<'_>,
         policy: &ValidatedPolicy,
+        emit: &(impl Fn(ReadingEvent) + Sync),
     ) -> (Option<Value>, Option<(ClefReservation, KnownClefCharge)>) {
-        let Some(evidence) = policy.billing() else {
+        let Some((evidence, bound)) = policy
+            .billing()
+            .and_then(|evidence| NeuronBound::reviewed(evidence).map(|bound| (evidence, bound)))
+        else {
+            emit(ReadingEvent::BillingUnverified);
             return (None, None);
         };
-        let Some(bound) = NeuronBound::reviewed(evidence) else {
-            return (None, None);
-        };
-        let Ok(Some(reservation)) = self.admission.reserve_clef(bound).await else {
-            return (None, None);
+        let reservation = match self.admission.reserve_clef(bound).await {
+            Ok(Some(reservation)) => reservation,
+            Ok(None) => {
+                emit(ReadingEvent::BudgetExhausted);
+                return (None, None);
+            }
+            Err(_) => {
+                emit(ReadingEvent::AdmissionFailure);
+                return (None, None);
+            }
         };
         let payload = ClefInput::for_question(question.text(), policy.profile());
         let dispatch_secs = self.clock.now_secs();
-        let Ok(result) = self.clef.invoke(payload).await else {
-            return (None, None);
+        let result = match self.clef.invoke(payload).await {
+            Ok(result) => result,
+            Err(error) => {
+                emit(match error {
+                    ClefError::Unavailable => ReadingEvent::ProviderFailure,
+                    ClefError::Deadline => ReadingEvent::ProviderTimeout,
+                });
+                return (None, None);
+            }
         };
         let response_at = self.clock.now_secs();
         let settlement = KnownClefCharge::from_report(
diff --git a/client/src/routes/readings.rs b/client/src/routes/readings.rs
index 42a5713..fa5602b 100644
--- a/client/src/routes/readings.rs
+++ b/client/src/routes/readings.rs
@@ -217,12 +217,15 @@ pub async fn intake(
         .and_then(|value| value.to_str().ok())
         .map(str::to_owned);
     match intake
-        .screen(ScreenRequest {
-            suggestion_id: body.suggestion_id,
-            question_text: body.question_text,
-            turnstile_proof,
-            client_ip,
-        })
+        .screen_with_events(
+            ScreenRequest {
+                suggestion_id: body.suggestion_id,
+                question_text: body.question_text,
+                turnstile_proof,
+                client_ip,
+            },
+            &|event| crate::reading_event::emit_http(event, &id),
+        )
         .await
     {
         Ok(outcome) => Json(intake_json(outcome)).into_response(),
diff --git a/scripts/smoke-reading-local.py b/scripts/smoke-reading-local.py
index afb9da3..3905738 100644
--- a/scripts/smoke-reading-local.py
+++ b/scripts/smoke-reading-local.py
@@ -11,6 +11,7 @@ from tempfile import TemporaryDirectory
 from threading import Thread
 from urllib.error import HTTPError, URLError
 from urllib.request import Request, urlopen
+from uuid import UUID
 import json
 import os
 import shutil
@@ -24,10 +25,16 @@ BACKEND = Path(__file__).resolve().parent.parent
 WRANGLER = BACKEND / "admin/node_modules/.bin/wrangler"
 DATABASE = "00000000-0000-0000-0000-000000000001"
 ORIGIN = "http://127.0.0.1:3000"
+SITEVERIFY_URL = "https://challenges.cloudflare.com/turnstile/v0/siteverify"
+BAD_TURNSTILE_URL = "https://synthetic-config.invalid/"
+CALLER_REQUEST_ID = "SYNTHETIC-CALLER-REQUEST-ID"
+PROVIDER_MARKER = "SYNTHETIC-PROVIDER-FAILURE"
+TURNSTILE_MARKERS = ("SYNTHETIC-REJECTED-PROOF", "SYNTHETIC-REDIRECT-PROOF")
+INTERNAL_FIXTURE_ERRORS = ("unexpected_fixture_egress", "unexpected_siteverify_shape")
 MARKER = "SYNTHETIC-PRIVATE-MARKER"
 LATE_MARKER = "SYNTHETIC-LATE-MARKER"
 BUDGET_MARKER = "SYNTHETIC-BUDGET-MARKER"
-QUESTION_MARKERS = (MARKER, LATE_MARKER, BUDGET_MARKER)
+QUESTION_MARKERS = (MARKER, LATE_MARKER, BUDGET_MARKER, PROVIDER_MARKER)
 
 
 def local_environment():
@@ -37,11 +44,21 @@ def local_environment():
     }
 
 
-class SiteVerify(BaseHTTPRequestHandler):
+class SiteVerifyFixture(BaseHTTPRequestHandler):
     def do_POST(self):
-        size = int(self.headers["Content-Length"])
-        data = json.loads(self.rfile.read(size))
-        body = json.dumps({"success": self.path == "/" and data.get("response") == "synthetic-proof"}).encode()
+        if self.path != "/":
+            self.server.redirect_hits += 1
+            self.send_error(500)
+            return
+        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
+        if data["response"] == TURNSTILE_MARKERS[1]:
+            self.server.redirect_responses += 1
+            self.send_response(307)
+            self.send_header("Location", "/unexpected-redirect-target")
+            self.send_header("Content-Length", "0")
+            self.end_headers()
+            return
+        body = json.dumps({"success": data["response"] == "synthetic-proof"}).encode()
         self.send_response(200)
         self.send_header("Content-Type", "application/json")
         self.send_header("Content-Length", str(len(body)))
@@ -58,12 +75,15 @@ def open_port():
         return listener.getsockname()[1]
 
 
-def request(base, method, path, data=None, bearer=None, origin=ORIGIN, client_ip="192.0.2.10"):
+def request(base, method, path, data=None, bearer=None, origin=ORIGIN, client_ip="192.0.2.10",
+            turnstile="synthetic-proof", extra_headers=None):
     headers = {"Origin": origin, "CF-Connecting-IP": client_ip}
     if bearer is not None:
         headers["Authorization"] = "Bearer " + bearer
     if data is not None:
-        headers.update({"Content-Type": "application/json", "CF-Turnstile-Response": "synthetic-proof"})
+        headers.update({"Content-Type": "application/json", "CF-Turnstile-Response": turnstile})
+    if extra_headers:
+        headers.update(extra_headers)
     req = Request(base + path, json.dumps(data).encode() if data is not None else None, headers, method=method)
     try:
         response = urlopen(req, timeout=20)
@@ -139,7 +159,7 @@ def typed_policy(base_policy, inspected):
     return json.dumps(draft).encode()
 
 
-def build_proxy(worker, temp):
+def build_proxy(worker, temp, siteverify_port):
     # The temporary worker spoofs the SDK binding type. Wrangler only supplies local D1.
     bundle = temp / "bundle"
     shutil.copytree(worker / "build", bundle)
@@ -148,6 +168,20 @@ def build_proxy(worker, temp):
         """
 import worker from "./index.js";
 
+const fetchLocal = globalThis.fetch;
+globalThis.fetch = async request => {
+    if (request.url !== "FIXTURE_SITEVERIFY_URL") {
+        console.error("unexpected_fixture_egress");
+        throw new Error("Unexpected outbound request in local fixture");
+    }
+    const payload = await request.clone().json();
+    if (request.method !== "POST" || request.redirect !== "manual" || payload.secret !== "synthetic") {
+        console.error("unexpected_siteverify_shape");
+        throw new Error("Unexpected Siteverify request");
+    }
+    return fetchLocal(new Request("http://127.0.0.1:FIXTURE_VERIFY_PORT/", request));
+};
+
 class Ai {
     async run(model, input) {
         const fields = input;
@@ -161,7 +195,9 @@ class Ai {
             || !plain(fields.questions.question_type.criteria)) {
             throw new Error("Unexpected synthetic Clef request schema");
         }
-        if (fields.state === "SYNTHETIC QUESTION") throw new Error("Synthetic provider unavailable");
+        if (fields.state === "SYNTHETIC QUESTION" || fields.state === "FIXTURE_PROVIDER_FAILURE") {
+            throw new Error("Synthetic provider unavailable");
+        }
         if (fields.state === "MARKER_LATE") {
             await new Promise(resolve => setTimeout(resolve, 2200));
         } else if (fields.state !== "MARKER_READY" && fields.state !== "MARKER_BUDGET") {
@@ -181,13 +217,20 @@ class Ai {
 
 export default {
     fetch(req, env, ctx) {
-        return worker.prototype.fetch.call({env: {...env, AI: new Ai()}, ctx}, req);
+        const fixtureEnv = {...env, AI: new Ai()};
+        if (req.headers.get("X-Reading-Fixture-Siteverify") === "unapproved") {
+            fixtureEnv.TURNSTILE_VERIFY_URL = "FIXTURE_BAD_URL";
+        }
+        return worker.prototype.fetch.call({env: fixtureEnv, ctx}, req);
     },
     scheduled(event, env, ctx) {
         return worker.prototype.scheduled.call({env, ctx}, event);
     },
 };
 """.replace("MARKER_READY", MARKER).replace("MARKER_LATE", LATE_MARKER).replace("MARKER_BUDGET", BUDGET_MARKER)
+        .replace("FIXTURE_SITEVERIFY_URL", SITEVERIFY_URL).replace("FIXTURE_BAD_URL", BAD_TURNSTILE_URL)
+        .replace("FIXTURE_PROVIDER_FAILURE", PROVIDER_MARKER)
+        .replace("FIXTURE_VERIFY_PORT", str(siteverify_port))
     )
     return proxy
 
@@ -265,6 +308,66 @@ def exercise_model_budget(checked, database):
         assert 7997 <= charged <= 8000
 
 
+def exercise_turnstile_boundary(base, state):
+    expected_events = {}
+    with sqlite3.connect(local_db(state)) as db:
+        for proof, invalid_config, expected, event in (
+            (TURNSTILE_MARKERS[0], False, 403, "turnstile_refused"),
+            (TURNSTILE_MARKERS[1], False, 503, "turnstile_error"),
+            ("synthetic-proof", True, 503, "turnstile_error"),
+        ):
+            extra = {"X-Request-Id": CALLER_REQUEST_ID}
+            if invalid_config:
+                extra["X-Reading-Fixture-Siteverify"] = "unapproved"
+            status, headers, body = request(
+                base, "POST", "/v1/readings/intake", data={"suggestion_id": "work-outcome"},
+                turnstile=proof, extra_headers=extra,
+            )
+            assert status == expected, status
+            assert headers.get("Cache-Control") == "no-store"
+            request_id = body["request_id"]
+            assert request_id == headers.get("x-request-id") and str(UUID(request_id)) == request_id
+            expected_events[request_id] = event
+        for table in ("reading_ip_admission", "reading_clef_reservation", "reading_sessions"):
+            assert db.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0] == 0
+        db.execute(
+            "CREATE TRIGGER fixture_admission_error BEFORE INSERT ON reading_ip_admission "
+            "BEGIN SELECT RAISE(ABORT, 'SYNTHETIC-ADMISSION-PRIVATE'); END"
+        )
+        db.commit()
+        try:
+            status, headers, body = request(base, "POST", "/v1/readings/intake",
+                                            data={"suggestion_id": "work-outcome"})
+            assert status == 503 and headers.get("Cache-Control") == "no-store"
+            expected_events[body["request_id"]] = "admission_failure"
+        finally:
+            db.execute("DROP TRIGGER fixture_admission_error")
+    return expected_events
+
+
+def assert_intake_events(worker_log, expected):
+    events = {}
+    saved_denials = 0
+    for line in worker_log.splitlines():
+        line = line.strip()
+        if not line.startswith("{"):
+            continue
+        event = json.loads(line)
+        if event.get("operation") == "saved_reading":
+            assert set(event) == {"operation", "outcome", "request_id"}
+            assert event["outcome"] == "inaccessible"
+            assert str(UUID(event["request_id"])) == event["request_id"]
+            saved_denials += 1
+        if event.get("operation") == "intake":
+            assert set(event) == {"operation", "outcome", "request_id"}
+            request_id = event["request_id"]
+            assert str(UUID(request_id)) == request_id and request_id not in events
+            events[request_id] = event["outcome"]
+    assert saved_denials > 0
+    assert all(events.get(request_id) == event for request_id, event in expected.items()), events
+    assert {"billing_unverified", "ip_limit", "provider_timeout", "provider_failure", "budget_exhausted"} <= set(events.values())
+
+
 def exercise(base, state, activate_typed):
     checked = partial(checked_request, base)
 
@@ -313,6 +416,8 @@ def exercise(base, state, activate_typed):
     database = local_db(state)
     exercise_ip_limit(checked, database)
     activate_typed()
+    _, failed = checked("POST", "/v1/readings/intake", (200,), data={"question_text": PROVIDER_MARKER})
+    assert failed["reason"] == "safety_unavailable" and failed["confirmation"] is None
     _, stopped = checked("POST", "/v1/readings/intake", (200,), data={"question_text": LATE_MARKER})
     assert stopped["reason"] == "safety_unavailable" and stopped["confirmation"] is None, stopped["reason"]
     _, intake = checked("POST", "/v1/readings/intake", (200,), data={"question_text": MARKER})
@@ -408,7 +513,11 @@ def main():
     if not WRANGLER.is_file() or not shutil.which("worker-build"):
         raise SystemExit("Install pinned backend/admin Wrangler and worker-build before the local smoke test.")
     env = local_environment()
-    with TemporaryDirectory(prefix="mmk-reading-smoke-") as temp, ThreadingHTTPServer(("127.0.0.1", 0), SiteVerify) as verify:
+    with (
+        TemporaryDirectory(prefix="mmk-reading-smoke-") as temp,
+        ThreadingHTTPServer(("127.0.0.1", 0), SiteVerifyFixture) as verify,
+    ):
+        verify.redirect_hits = verify.redirect_responses = 0
         worker = BACKEND / "client"
         subprocess.run(["worker-build", "--dev", "--no-opt"], cwd=worker, env=env, check=True, timeout=420)
         temp = Path(temp)
@@ -416,8 +525,8 @@ def main():
         state.mkdir(mode=0o700)
         config = temp / "wrangler.json"
         config.write_text(json.dumps({
-            "name":"mmk-reading-smoke", "main":str(build_proxy(worker, temp)), "compatibility_date":"2026-11-01",
-            "vars":{"ENVIRONMENT":"dev","ALLOWED_ORIGINS":ORIGIN,"TURNSTILE_VERIFY_URL":f"http://127.0.0.1:{verify.server_port}/",
+            "name":"mmk-reading-smoke", "main":str(build_proxy(worker, temp, verify.server_port)), "compatibility_date":"2026-11-01",
+            "vars":{"ENVIRONMENT":"dev","ALLOWED_ORIGINS":ORIGIN,"TURNSTILE_VERIFY_URL":SITEVERIFY_URL,
                     "JWKS_URL":"http://127.0.0.1:1/","JWT_ISSUER":"synthetic","JWT_AUDIENCE":"synthetic",
                     "TURNSTILE_SECRET_KEY":"synthetic", "READING_LIMITER_KEY":"ab" * 32},
             "d1_databases":[{"binding":"DB","database_name":"maemorkratai-db-dev","database_id":DATABASE,
@@ -455,14 +564,18 @@ def main():
         verify_thread.start()
         try:
             with running_worker(wrangler, env, log_path) as base:
+                expected_events = exercise_turnstile_boundary(base, state)
                 saved, proof, missing = exercise(base, state, activate_typed)
             with running_worker(wrangler, env, log_path) as base:
                 exercise_after_restart(base, state, saved, proof, missing)
         finally:
             verify.shutdown()
             verify_thread.join(timeout=10)
+        assert verify.redirect_responses == 1 and verify.redirect_hits == 0
         worker_log = log_path.read_text(errors="replace")
-        assert all(marker not in worker_log for marker in QUESTION_MARKERS)
+        private_markers = QUESTION_MARKERS + TURNSTILE_MARKERS + (CALLER_REQUEST_ID, BAD_TURNSTILE_URL, "SYNTHETIC-ADMISSION-PRIVATE")
+        assert all(marker not in worker_log for marker in private_markers + INTERNAL_FIXTURE_ERRORS)
+        assert_intake_events(worker_log, expected_events)
     print("Local customer reading Worker checks passed.")
 
 
```

## Green and standards

Run `cargo test --locked -p backend-client --lib` and `make smoke-reading-local`. The new endpoint and outcome tests pass. The smoke uses a fixture-only fetch interceptor that throws on unexpected destinations. Verify 403 for Siteverify refusal, 503 for an invalid configured destination or a 307 from the local Siteverify server. The redirect target receives zero requests. Verify zero rows created before those responses, distinct sanitized events for intake and saved-reading denial, and no private markers. The real production transport is compiled and exercised through the fixture, with no external call. Run the standards in the overview.
