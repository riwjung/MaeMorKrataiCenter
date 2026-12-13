---
model: sonnet
effort: medium
---

# Normalize saved-reading path errors

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Apply the router regression patch. It compares the shared JSON response on each matched saved-reading operation.

```diff
diff --git a/client/tests/spec_003b_http.rs b/client/tests/spec_003b_http.rs
index 79b0226..b477a85 100644
--- a/client/tests/spec_003b_http.rs
+++ b/client/tests/spec_003b_http.rs
@@ -137,3 +137,38 @@ fn reading_json_has_the_shared_error_envelope_and_body_limit() {
         }
     });
 }
+
+#[test]
+fn saved_routes_return_uniform_inaccessible_envelopes() {
+    let app = build_router(tiny_store().into_ports(Environment::Staging));
+    block_on(async {
+        for (method, suffix) in [
+            (Method::GET, ""),
+            (Method::POST, "/expansion"),
+            (Method::DELETE, ""),
+        ] {
+            for capture in ["a", "%FF", "AAAAAAAAAAAAAAAAAAAAAA"] {
+                let origin = "https://staging.maemorkratai.com";
+                let req = Request::builder()
+                    .method(method.clone())
+                    .uri(format!("/v1/readings/{capture}{suffix}"))
+                    .header(header::ORIGIN, origin)
+                    .header("x-request-id", "untrusted-marker")
+                    .body(Body::empty())
+                    .unwrap();
+                let res = app.clone().oneshot(req).await.unwrap();
+                assert_eq!(res.status(), StatusCode::NOT_FOUND);
+                assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
+                assert_eq!(res.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
+                let id = res.headers()["x-request-id"].to_str().unwrap().to_owned();
+                assert!(uuid::Uuid::parse_str(&id).is_ok());
+                assert_eq!(
+                    body_json(res).await,
+                    serde_json::json!({
+                        "code": "NOT_FOUND", "message": "ไม่พบคำอ่านนี้", "request_id": id
+                    })
+                );
+            }
+        }
+    });
+}
```

## Red

Run `cargo test --locked -p backend-client --test spec_003b_http`. The malformed capture case fails because Axum returns 400 before the reading handler.

## Implementation

```diff
diff --git a/client/src/routes/readings.rs b/client/src/routes/readings.rs
index 42a5713..04fb27e 100644
--- a/client/src/routes/readings.rs
+++ b/client/src/routes/readings.rs
@@ -1,5 +1,6 @@
 use crate::error::ClientError;
 use crate::middleware::security::{RequestId, ValidatedJson};
+use crate::reading_event::{emit_http, ReadingEvent};
 use crate::readings::intake::{
     IntakeAction, IntakeError, IntakeOutcome, IntakeReason, IntakeService, ReadingOptions,
     ScreenRequest,
@@ -10,7 +11,7 @@ use crate::readings::lifecycle::{
 use crate::readings::store::{
     AuthorizedReading, Selection, SessionBearer, SessionProof, StageText,
 };
-use axum::extract::Path;
+use axum::extract::{rejection::PathRejection, Path};
 use axum::http::{header, HeaderMap, StatusCode};
 use axum::response::{IntoResponse, Response};
 use axum::{Extension, Json};
@@ -66,6 +67,7 @@ fn unavailable(request_id: &RequestId) -> Response {
 }
 
 fn inaccessible(request_id: &RequestId) -> Response {
+    emit_http(ReadingEvent::Inaccessible, request_id);
     failure(StatusCode::NOT_FOUND, "NOT_FOUND", "ไม่พบคำอ่านนี้", request_id)
 }
 
@@ -285,10 +287,11 @@ pub async fn confirm(
 pub async fn retrieve(
     Extension(services): Extension<ReadingServices>,
     Extension(id): Extension<RequestId>,
-    Path(raw): Path<String>,
+    path: Result<Path<String>, PathRejection>,
     headers: HeaderMap,
 ) -> Response {
-    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
+    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
         return inaccessible(&id);
     };
     let Some(lifecycle) = services.lifecycle else {
@@ -304,10 +307,11 @@ pub async fn retrieve(
 pub async fn expand(
     Extension(services): Extension<ReadingServices>,
     Extension(id): Extension<RequestId>,
-    Path(raw): Path<String>,
+    path: Result<Path<String>, PathRejection>,
     headers: HeaderMap,
 ) -> Response {
-    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
+    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
         return inaccessible(&id);
     };
     let Some(lifecycle) = services.lifecycle else {
@@ -329,10 +333,11 @@ pub async fn expand(
 pub async fn remove(
     Extension(services): Extension<ReadingServices>,
     Extension(id): Extension<RequestId>,
-    Path(raw): Path<String>,
+    path: Result<Path<String>, PathRejection>,
     headers: HeaderMap,
 ) -> Response {
-    let (Ok(reading_id), Some(proof)) = (raw.parse(), proof(&headers)) else {
+    let reading_id = path.ok().and_then(|Path(raw)| raw.parse().ok());
+    let (Some(reading_id), Some(proof)) = (reading_id, proof(&headers)) else {
         return inaccessible(&id);
     };
     let Some(lifecycle) = services.lifecycle else {
```

## Green and standards

Run `cargo test --locked -p backend-client --test spec_003b_http`. Expect four passes, including consistent status, copy, request ID, no-store and existing CORS. Run the standards in the overview.
