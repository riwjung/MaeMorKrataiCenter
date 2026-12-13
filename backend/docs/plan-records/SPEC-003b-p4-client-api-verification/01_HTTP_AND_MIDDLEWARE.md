---
model: sonnet
effort: medium
reason: "Register the six customer operations and test their response boundaries."
---

# HTTP and middleware

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply each patch from the project root with `git apply --check`, then `git apply`. Run commands from `backend/`. Use the standards commands in the overview after green.

## Harness and tests

Use the existing `MemoryClientStore` and `tower::ServiceExt` harness. Apply the test patch first.

```diff
diff --git a/backend/client/tests/spec_003b_http.rs b/backend/client/tests/spec_003b_http.rs
new file mode 100644
index 0000000..79b0226
--- /dev/null
+++ b/backend/client/tests/spec_003b_http.rs
@@ -0,0 +1,139 @@
+mod support;
+
+use axum::body::Body;
+use axum::http::{header, Method, Request, StatusCode};
+use backend_client::{build_router, config::Environment};
+use support::{block_on, body_json, tiny_store};
+use tower::ServiceExt;
+
+#[test]
+fn reading_routes_reserve_methods_and_keep_existing_cache() {
+    let app = build_router(tiny_store().into_ports(Environment::Staging));
+    block_on(async {
+        for (method, path, expected) in [
+            (
+                Method::GET,
+                "/v1/reading-options",
+                StatusCode::SERVICE_UNAVAILABLE,
+            ),
+            (
+                Method::POST,
+                "/v1/readings/intake",
+                StatusCode::SERVICE_UNAVAILABLE,
+            ),
+            (
+                Method::POST,
+                "/v1/readings",
+                StatusCode::SERVICE_UNAVAILABLE,
+            ),
+            (Method::GET, "/v1/readings/a", StatusCode::NOT_FOUND),
+            (
+                Method::POST,
+                "/v1/readings/a/expansion",
+                StatusCode::NOT_FOUND,
+            ),
+            (Method::DELETE, "/v1/readings/a", StatusCode::NOT_FOUND),
+            (
+                Method::PATCH,
+                "/v1/readings/a",
+                StatusCode::METHOD_NOT_ALLOWED,
+            ),
+            (Method::GET, "/v1/readings/a/unknown", StatusCode::NOT_FOUND),
+        ] {
+            let body = if path == "/v1/readings" {
+                r#"{"intake_id":"a","release_generation":1,"selection":{"category":"work","question_type":"direction","relationship_status":null}}"#
+            } else {
+                "{}"
+            };
+            let req = Request::builder()
+                .method(method)
+                .uri(path)
+                .header(header::CONTENT_TYPE, "application/json")
+                .body(Body::from(body))
+                .unwrap();
+            let response = app.clone().oneshot(req).await.unwrap();
+            assert_eq!(response.status(), expected, "{path}");
+            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
+            if expected == StatusCode::METHOD_NOT_ALLOWED {
+                let allow = response.headers()[header::ALLOW].to_str().unwrap();
+                assert!(allow.split(',').any(|value| value.trim() == "DELETE"));
+            }
+            assert!(body_json(response).await["request_id"].is_string());
+        }
+        let request = Request::get("/v1/cards").body(Body::empty()).unwrap();
+        let response = app.clone().oneshot(request).await.unwrap();
+        assert_eq!(
+            response.headers()[header::CACHE_CONTROL],
+            "public, max-age=600"
+        );
+    });
+}
+
+#[test]
+fn reading_origin_policy_blocks_bearer_get_and_supports_delete_preflight() {
+    let app = build_router(tiny_store().into_ports(Environment::Staging));
+    block_on(async {
+        let req = Request::get("/v1/readings/a")
+            .header(header::ORIGIN, "https://untrusted.example")
+            .header(header::AUTHORIZATION, "Bearer example")
+            .header("x-request-id", "customer-controlled-marker")
+            .body(Body::empty())
+            .unwrap();
+        let response = app.clone().oneshot(req).await.unwrap();
+        assert_eq!(response.status(), StatusCode::FORBIDDEN);
+        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
+        assert_ne!(
+            response.headers()["x-request-id"],
+            "customer-controlled-marker"
+        );
+        assert!(!response
+            .headers()
+            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
+
+        let req = Request::builder()
+            .method(Method::OPTIONS)
+            .uri("/v1/readings/a")
+            .header(header::ORIGIN, "https://staging.maemorkratai.com")
+            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "DELETE")
+            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
+            .body(Body::empty())
+            .unwrap();
+        let response = app.oneshot(req).await.unwrap();
+        assert_eq!(response.status(), StatusCode::NO_CONTENT);
+        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
+        assert!(response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS]
+            .to_str()
+            .unwrap()
+            .contains("DELETE"));
+        assert!(response.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS]
+            .to_str()
+            .unwrap()
+            .contains("Authorization"));
+    });
+}
+
+#[test]
+fn reading_json_has_the_shared_error_envelope_and_body_limit() {
+    let app = build_router(tiny_store().into_ports(Environment::Staging));
+    block_on(async {
+        for path in ["/v1/readings/intake", "/v1/readings"] {
+            for (body, expected, code) in [
+                ("{".to_owned(), StatusCode::BAD_REQUEST, "BAD_REQUEST"),
+                (
+                    "x".repeat(32 * 1024 + 1),
+                    StatusCode::PAYLOAD_TOO_LARGE,
+                    "PAYLOAD_TOO_LARGE",
+                ),
+            ] {
+                let request = Request::post(path)
+                    .header(header::CONTENT_TYPE, "application/json")
+                    .body(Body::from(body))
+                    .unwrap();
+                let response = app.clone().oneshot(request).await.unwrap();
+                assert_eq!(response.status(), expected, "{path}");
+                assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
+                assert_eq!(body_json(response).await["code"], code);
+            }
+        }
+    });
+}
```

## Red

Run `cargo test --locked -p backend-client --test spec_003b_http`. The new routes are absent before registration and the reading preflight lacks DELETE. Expect the route and preflight tests to fail. The shared body cap may already reject oversized requests.

## Implementation

```diff
diff --git a/backend/client/src/lib.rs b/backend/client/src/lib.rs
--- a/backend/client/src/lib.rs
+++ b/backend/client/src/lib.rs
@@ -14,22 +14,36 @@
 use crate::ports::ClientPorts;
 use crate::routes::health::{fallback_method_not_allowed, fallback_not_found, get_health};
 use crate::routes::master_data::{get_card_art, get_cards, get_daily_cards, get_reading_config};
+use crate::routes::readings::{self as reading_routes, ReadingServices};
 use axum::middleware::from_fn_with_state;
-use axum::routing::get;
-use axum::Router;
+use axum::routing::{get, post};
+use axum::{Extension, Router};
 use tower_service::Service;
 use worker::{event, Context, Env, HttpRequest};
 
 pub fn build_router(ports: ClientPorts) -> Router {
+    build_router_with_readings(ports, ReadingServices::default())
+}
+
+pub fn build_router_with_readings(ports: ClientPorts, services: ReadingServices) -> Router {
     Router::new()
         .route("/health", get(get_health))
         .route("/v1/cards", get(get_cards))
         .route("/v1/daily-cards", get(get_daily_cards))
         .route("/v1/card-art", get(get_card_art))
         .route("/v1/reading-config", get(get_reading_config))
+        .route("/v1/reading-options", get(reading_routes::options))
+        .route("/v1/readings/intake", post(reading_routes::intake))
+        .route("/v1/readings", post(reading_routes::confirm))
+        .route(
+            "/v1/readings/{id}",
+            get(reading_routes::retrieve).delete(reading_routes::remove),
+        )
+        .route("/v1/readings/{id}/expansion", post(reading_routes::expand))
         // Must come after every `.route(...)`: it is applied to the routes registered so far.
         .method_not_allowed_fallback(fallback_method_not_allowed)
         .fallback(fallback_not_found)
+        .layer(Extension(services))
         .layer(from_fn_with_state(
             ports.clone(),
             security_pipeline_middleware,
diff --git a/backend/client/src/middleware/security.rs b/backend/client/src/middleware/security.rs
--- a/backend/client/src/middleware/security.rs
+++ b/backend/client/src/middleware/security.rs
@@ -34,9 +34,11 @@
     mut req: Request,
     next: Next,
 ) -> Response {
-    let req_id = req
-        .headers()
-        .get("x-request-id")
+    let reading_path = is_reading_path(req.uri().path());
+    let request_id = (!reading_path)
+        .then(|| req.headers().get("x-request-id"))
+        .flatten();
+    let req_id = request_id
         .and_then(|v| v.to_str().ok())
         .map(str::trim)
         .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic()))
@@ -45,9 +47,8 @@
 
     req.extensions_mut().insert(RequestId(req_id.clone()));
 
-    let origin = req
-        .headers()
-        .get(header::ORIGIN)
+    let origin_header = req.headers().get(header::ORIGIN);
+    let origin = origin_header
         .and_then(|v| v.to_str().ok())
         .map(str::trim)
         .map(ToString::to_string);
@@ -62,8 +63,8 @@
             if origin_allowed {
                 let mut res = Response::new(Body::empty());
                 *res.status_mut() = StatusCode::NO_CONTENT;
-                apply_cors_headers(&mut res, orig);
-                apply_security_headers(&mut res, &req_id, false);
+                apply_cors_headers(&mut res, orig, reading_path);
+                apply_security_headers(&mut res, &req_id, reading_path);
                 return res;
             }
         }
@@ -73,7 +74,7 @@
         return res;
     }
 
-    if origin.is_some() && !origin_allowed && is_state_changing(&method) {
+    if origin_header.is_some() && !origin_allowed && (reading_path || is_state_changing(&method)) {
         let mut res = ClientError::forbidden("Cross-origin request rejected.")
             .into_response_with_request_id(&req_id);
         apply_security_headers(&mut res, &req_id, true);
@@ -82,7 +83,11 @@
 
     let rate_key = format!(
         "global:{}:{}",
-        req.uri().path(),
+        if reading_path {
+            "/v1/readings"
+        } else {
+            req.uri().path()
+        },
         client_ip_from_headers(req.headers())
     );
     match ports.rate_limiter.check_limit(&rate_key).await {
@@ -91,7 +96,7 @@
             let mut res = ClientError::rate_limited().into_response_with_request_id(&req_id);
             if origin_allowed {
                 if let Some(ref orig) = origin {
-                    apply_cors_headers(&mut res, orig);
+                    apply_cors_headers(&mut res, orig, reading_path);
                 }
             }
             apply_security_headers(&mut res, &req_id, true);
@@ -118,7 +123,7 @@
                     ClientError::payload_too_large().into_response_with_request_id(&req_id);
                 if origin_allowed {
                     if let Some(ref orig) = origin {
-                        apply_cors_headers(&mut res, orig);
+                        apply_cors_headers(&mut res, orig, reading_path);
                     }
                 }
                 apply_security_headers(&mut res, &req_id, true);
@@ -134,7 +139,7 @@
             let mut res = ClientError::payload_too_large().into_response_with_request_id(&req_id);
             if origin_allowed {
                 if let Some(ref orig) = origin {
-                    apply_cors_headers(&mut res, orig);
+                    apply_cors_headers(&mut res, orig, reading_path);
                 }
             }
             apply_security_headers(&mut res, &req_id, true);
@@ -146,12 +151,16 @@
     let mut res = next.run(rebuilt).await;
     if origin_allowed {
         if let Some(ref orig) = origin {
-            apply_cors_headers(&mut res, orig);
+            apply_cors_headers(&mut res, orig, reading_path);
         }
     }
     let preserve_cache = res.headers().contains_key(header::CACHE_CONTROL);
-    apply_security_headers(&mut res, &req_id, !preserve_cache);
+    apply_security_headers(&mut res, &req_id, reading_path || !preserve_cache);
     res
+}
+
+fn is_reading_path(path: &str) -> bool {
+    path == "/v1/reading-options" || path == "/v1/readings" || path.starts_with("/v1/readings/")
 }
 
 fn is_state_changing(method: &Method) -> bool {
@@ -161,14 +170,18 @@
     )
 }
 
-fn apply_cors_headers(res: &mut Response, allowed_origin: &str) {
+fn apply_cors_headers(res: &mut Response, allowed_origin: &str, reading_path: bool) {
     let headers = res.headers_mut();
     if let Ok(val) = HeaderValue::from_str(allowed_origin) {
         headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
     }
     headers.insert(
         header::ACCESS_CONTROL_ALLOW_METHODS,
-        HeaderValue::from_static("GET, POST, OPTIONS"),
+        HeaderValue::from_static(if reading_path {
+            "GET, HEAD, POST, DELETE, OPTIONS"
+        } else {
+            "GET, POST, OPTIONS"
+        }),
     );
     headers.insert(
         header::ACCESS_CONTROL_ALLOW_HEADERS,
diff --git a/backend/client/src/routes/mod.rs b/backend/client/src/routes/mod.rs
--- a/backend/client/src/routes/mod.rs
+++ b/backend/client/src/routes/mod.rs
@@ -1,2 +1,3 @@
 pub mod health;
 pub mod master_data;
+pub mod readings;
diff --git a/backend/client/src/routes/readings.rs b/backend/client/src/routes/readings.rs
new file mode 100644
index 0000000..42a5713
--- /dev/null
+++ b/backend/client/src/routes/readings.rs
@@ -0,0 +1,346 @@
+use crate::error::ClientError;
+use crate::middleware::security::{RequestId, ValidatedJson};
+use crate::readings::intake::{
+    IntakeAction, IntakeError, IntakeOutcome, IntakeReason, IntakeService, ReadingOptions,
+    ScreenRequest,
+};
+use crate::readings::lifecycle::{
+    ConfirmCommand, ConfirmOutcome, ExpandOutcome, ReadingService, SelectionProblem,
+};
+use crate::readings::store::{
+    AuthorizedReading, Selection, SessionBearer, SessionProof, StageText,
+};
+use axum::extract::Path;
+use axum::http::{header, HeaderMap, StatusCode};
+use axum::response::{IntoResponse, Response};
+use axum::{Extension, Json};
+use backend_engine_a::evaluation::UNAVAILABLE_ANSWER;
+use backend_engine_a::knowledge::ContextKey;
+use serde::Deserialize;
+use serde_json::{json, Value};
+use std::sync::Arc;
+
+#[derive(Clone, Default)]
+pub struct ReadingServices {
+    pub intake: Option<Arc<IntakeService>>,
+    pub lifecycle: Option<Arc<ReadingService>>,
+}
+
+#[derive(Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct IntakeBody {
+    suggestion_id: Option<String>,
+    question_text: Option<String>,
+}
+
+#[derive(Deserialize)]
+#[serde(deny_unknown_fields)]
+pub struct ConfirmBody {
+    intake_id: String,
+    release_generation: u64,
+    selection: Selection,
+}
+
+fn failure(
+    status: StatusCode,
+    code: &'static str,
+    message: &str,
+    request_id: &RequestId,
+) -> Response {
+    ClientError {
+        status,
+        code,
+        public_message: message.to_owned(),
+        internal_detail: None,
+    }
+    .into_response_with_request_id(&request_id.0)
+}
+
+fn unavailable(request_id: &RequestId) -> Response {
+    failure(
+        StatusCode::SERVICE_UNAVAILABLE,
+        "SERVICE_UNAVAILABLE",
+        "ระบบอ่านไพ่ยังไม่พร้อมให้บริการ",
+        request_id,
+    )
+}
+
+fn inaccessible(request_id: &RequestId) -> Response {
+    failure(StatusCode::NOT_FOUND, "NOT_FOUND", "ไม่พบคำอ่านนี้", request_id)
+}
+
+fn intake_failure(error: IntakeError, request_id: &RequestId) -> Response {
+    match error {
+        IntakeError::Unavailable => unavailable(request_id),
+        IntakeError::TurnstileRejected => failure(
+            StatusCode::FORBIDDEN,
+            "TURNSTILE_FAILED",
+            "กรุณายืนยันการตรวจสอบก่อนส่งคำถาม",
+            request_id,
+        ),
+        IntakeError::RateLimited => failure(
+            StatusCode::TOO_MANY_REQUESTS,
+            "RATE_LIMITED",
+            "ส่งคำถามถึงขีดจำกัดแล้ว กรุณาลองใหม่ภายหลัง",
+            request_id,
+        ),
+    }
+}
+
+fn proof(headers: &HeaderMap) -> Option<SessionProof> {
+    let mut values = headers.get_all(header::AUTHORIZATION).iter();
+    let value = values.next()?.to_str().ok()?;
+    if values.next().is_some() {
+        return None;
+    }
+    let (scheme, secret) = value.split_once(' ')?;
+    scheme.eq_ignore_ascii_case("bearer").then_some(())?;
+    SessionBearer::parse(secret).map(|bearer| bearer.proof())
+}
+
+fn pair_json(pair: ContextKey) -> Value {
+    json!({ "category": pair.category, "question_type": pair.intent })
+}
+
+fn options_json(options: ReadingOptions) -> Value {
+    json!({
+        "release_generation": options.release_generation,
+        "supported_pairs": options.supported_pairs.into_iter().map(pair_json).collect::<Vec<_>>(),
+        "relationship_statuses": options.relationship_statuses.into_iter().map(|status| json!({ "key": status.key, "label": status.label })).collect::<Vec<_>>(),
+        "suggestions": options.suggestions.into_iter().map(|suggestion| json!({ "id": suggestion.id, "text": suggestion.text, "pair": pair_json(suggestion.pair) })).collect::<Vec<_>>(),
+    })
+}
+
+fn intake_json(outcome: IntakeOutcome) -> Value {
+    let action = match outcome.action {
+        IntakeAction::Proceed => "proceed",
+        IntakeAction::SelectAgain => "select_again",
+        IntakeAction::Revise => "revise",
+        IntakeAction::Stop => "stop",
+    };
+    let reason = match outcome.reason {
+        IntakeReason::Ready => "ready",
+        IntakeReason::SelectClassification => "select_classification",
+        IntakeReason::SelectRelationshipStatus => "select_relationship_status",
+        IntakeReason::ChooseSource => "choose_source",
+        IntakeReason::CorrectText => "correct_text",
+        IntakeReason::SuggestionUnavailable => "suggestion_unavailable",
+        IntakeReason::ScreeningChanged => "screening_changed",
+        IntakeReason::TypedDisabled => "typed_disabled",
+        IntakeReason::SelfHarm => "self_harm",
+        IntakeReason::OutOfScope => "out_of_scope",
+        IntakeReason::Equivocal => "equivocal",
+        IntakeReason::MultipleQuestions => "multiple_questions",
+        IntakeReason::DirectComparison => "direct_comparison",
+        IntakeReason::SafetyUnavailable => "safety_unavailable",
+    };
+    json!({
+        "action": action,
+        "reason": reason,
+        "message": outcome.message,
+        "options": outcome.options.map(options_json),
+        "recommendation": outcome.recommendation.map(pair_json),
+        "confirmation": outcome.confirmation.map(|grant| json!({
+            "intake_id": grant.intake_id.as_str(),
+            "bearer": grant.bearer.into_response_secret(),
+            "expires_at": grant.expires_at,
+        })),
+    })
+}
+
+fn stage_json(stage: StageText) -> Value {
+    match stage {
+        StageText::Ready(text) => json!({ "status": "answered", "text_th": text }),
+        StageText::NeedsOwner => {
+            json!({ "status": "needs_owner", "text_th": [UNAVAILABLE_ANSWER] })
+        }
+    }
+}
+
+fn reading_json(reading: AuthorizedReading) -> Value {
+    json!({
+        "id": reading.id.as_str(),
+        "release_id": reading.release_id,
+        "selection": reading.selection,
+        "started_at": reading.started_at,
+        "expires_at": reading.expires_at,
+        "baseline": { "cards": reading.baseline.cards, "result": stage_json(reading.baseline.result) },
+        "expansion": reading.expansion.map(|stage| json!({
+            "card": stage.card,
+            "result": stage_json(stage.result),
+            "advice_target": stage.advice_target,
+        })),
+    })
+}
+
+fn reading_response(status: StatusCode, reading: AuthorizedReading) -> Response {
+    let location =
+        (status == StatusCode::CREATED).then(|| format!("/v1/readings/{}", reading.id.as_str()));
+    let mut response = (status, Json(reading_json(reading))).into_response();
+    if let Some(location) = location.and_then(|value| value.parse().ok()) {
+        response.headers_mut().insert(header::LOCATION, location);
+    }
+    response
+}
+
+pub async fn options(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+) -> Response {
+    let Some(intake) = services.intake else {
+        return unavailable(&id);
+    };
+    match intake.options().await {
+        Ok(options) => Json(options_json(options)).into_response(),
+        Err(error) => intake_failure(error, &id),
+    }
+}
+
+pub async fn intake(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+    headers: HeaderMap,
+    ValidatedJson(body): ValidatedJson<IntakeBody>,
+) -> Response {
+    let Some(intake) = services.intake else {
+        return unavailable(&id);
+    };
+    let Some(client_ip) = headers
+        .get("cf-connecting-ip")
+        .and_then(|value| value.to_str().ok())
+        .and_then(|ip| ip.parse().ok())
+    else {
+        return unavailable(&id);
+    };
+    let turnstile_proof = headers
+        .get("cf-turnstile-response")
+        .and_then(|value| value.to_str().ok())
+        .map(str::to_owned);
+    match intake
+        .screen(ScreenRequest {
+            suggestion_id: body.suggestion_id,
+            question_text: body.question_text,
+            turnstile_proof,
+            client_ip,
+        })
+        .await
+    {
+        Ok(outcome) => Json(intake_json(outcome)).into_response(),
+        Err(error) => intake_failure(error, &id),
+    }
+}
+
+fn action(action: &str, reason: &str, options: Option<ReadingOptions>) -> Response {
+    (
+        StatusCode::CONFLICT,
+        Json(json!({ "action": action, "reason": reason, "options": options.map(options_json) })),
+    )
+        .into_response()
+}
+
+pub async fn confirm(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+    headers: HeaderMap,
+    ValidatedJson(body): ValidatedJson<ConfirmBody>,
+) -> Response {
+    let Some(lifecycle) = services.lifecycle else {
+        return unavailable(&id);
+    };
+    let Ok(intake_id) = body.intake_id.parse() else {
+        return inaccessible(&id);
+    };
+    let proof = proof(&headers);
+    let command = ConfirmCommand {
+        intake_id,
+        release_generation: body.release_generation,
+        selection: body.selection,
+    };
+    match lifecycle.confirm(command, proof.as_ref()).await {
+        Ok(ConfirmOutcome::Created(reading)) => reading_response(StatusCode::CREATED, reading),
+        Ok(ConfirmOutcome::Replay(reading)) => reading_response(StatusCode::OK, reading),
+        Ok(ConfirmOutcome::Reselect { problem, options }) => {
+            let reason = match problem {
+                SelectionProblem::Pair => "pair_unavailable",
+                SelectionProblem::SuggestionPair => "suggestion_unavailable",
+                SelectionProblem::RelationshipStatus => "select_relationship_status",
+            };
+            action("select_again", reason, Some(options))
+        }
+        Ok(ConfirmOutcome::Reconfirm(options)) => {
+            action("reconfirm", "release_changed", Some(options))
+        }
+        Ok(ConfirmOutcome::Rescreen) => action("rescreen", "screening_changed", None),
+        Ok(ConfirmOutcome::Inaccessible) => inaccessible(&id),
+        Ok(ConfirmOutcome::SelectionConflict) => failure(
+            StatusCode::CONFLICT,
+            "CONFIRMATION_USED",
+            "คำยืนยันนี้ถูกใช้ไปแล้ว",
+            &id,
+        ),
+        Ok(ConfirmOutcome::Unavailable) | Err(_) => unavailable(&id),
+    }
+}
+
+pub async fn retrieve(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+    Path(raw): Path<String>,
+    headers: HeaderMap,
+) -> Response {
+    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+        return inaccessible(&id);
+    };
+    let Some(lifecycle) = services.lifecycle else {
+        return unavailable(&id);
+    };
+    match lifecycle.retrieve(&reading_id, Some(&proof)).await {
+        Ok(Some(reading)) => reading_response(StatusCode::OK, reading),
+        Ok(None) => inaccessible(&id),
+        Err(_) => unavailable(&id),
+    }
+}
+
+pub async fn expand(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+    Path(raw): Path<String>,
+    headers: HeaderMap,
+) -> Response {
+    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+        return inaccessible(&id);
+    };
+    let Some(lifecycle) = services.lifecycle else {
+        return unavailable(&id);
+    };
+    match lifecycle.expand(&reading_id, Some(&proof)).await {
+        Ok(ExpandOutcome::Ready(reading)) => reading_response(StatusCode::OK, reading),
+        Ok(ExpandOutcome::BaselineNeedsOwner(_)) => failure(
+            StatusCode::CONFLICT,
+            "BASELINE_NEEDS_OWNER",
+            UNAVAILABLE_ANSWER,
+            &id,
+        ),
+        Ok(ExpandOutcome::Inaccessible) => inaccessible(&id),
+        Err(_) => unavailable(&id),
+    }
+}
+
+pub async fn remove(
+    Extension(services): Extension<ReadingServices>,
+    Extension(id): Extension<RequestId>,
+    Path(raw): Path<String>,
+    headers: HeaderMap,
+) -> Response {
+    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+        return inaccessible(&id);
+    };
+    let Some(lifecycle) = services.lifecycle else {
+        return unavailable(&id);
+    };
+    match lifecycle.delete(&reading_id, Some(&proof)).await {
+        Ok(true) => StatusCode::NO_CONTENT.into_response(),
+        Ok(false) => inaccessible(&id),
+        Err(_) => unavailable(&id),
+    }
+}
```

## Green

Run `cargo test --locked -p backend-client --test spec_003b_http`. Expect three passes. Run the client scenario suite to verify the public cache and error contracts as well.
