---
model: sonnet
effort: medium
reason: "Compose D1, intake and reading services in the Worker and add scheduled expiry cleanup."
---

# Worker composition

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply each patch from the project root with `git apply --check`, then `git apply`. Run commands from `backend/`. Use the standards commands in the overview after green.

## Harness and tests

Use the HTTP suite from Task 01 for host routing. The wasm type check exercises SDK calls and the scheduled entry point. Task 04 exercises this production composition with local bindings.

Run `cargo check --locked -p backend-client --target wasm32-unknown-unknown` with the single new adapter module declaration and the adapter file absent. Expect `E0583` for `reading_services`. Apply the complete patch to an unmodified Task 01 tree by undoing that temporary declaration first.

## Implementation

```diff
diff --git a/backend/client/src/lib.rs b/backend/client/src/lib.rs
--- a/backend/client/src/lib.rs
+++ b/backend/client/src/lib.rs
@@ -57,12 +57,18 @@
     env: Env,
     _ctx: Context,
 ) -> worker::Result<http::Response<axum::body::Body>> {
-    let adapter = WorkerClientAdapter::new(env);
+    let adapter = WorkerClientAdapter::new(env.clone());
     let ports = match adapter.into_ports() {
         Ok(p) => p,
         Err(err) => return Ok(err.into_response_with_request_id("startup")),
     };
 
+    #[cfg(target_arch = "wasm32")]
+    let mut router = build_router_with_readings(
+        ports.clone(),
+        adapters::reading_services::from_env(&env, &ports),
+    );
+    #[cfg(not(target_arch = "wasm32"))]
     let mut router = build_router(ports);
     let axum_req = req.map(axum::body::Body::new);
     match router.call(axum_req).await {
@@ -71,3 +77,13 @@
             .into_response_with_request_id("dispatch")),
     }
 }
+
+#[cfg(target_arch = "wasm32")]
+#[event(scheduled)]
+async fn scheduled(_event: worker::ScheduledEvent, env: Env, context: worker::ScheduleContext) {
+    context.wait_until(async move {
+        if adapters::reading_services::cleanup(&env).await.is_err() {
+            worker::console_error!("reading cleanup failed; the next scheduled pass can retry");
+        }
+    });
+}
diff --git a/backend/client/src/adapters/mod.rs b/backend/client/src/adapters/mod.rs
--- a/backend/client/src/adapters/mod.rs
+++ b/backend/client/src/adapters/mod.rs
@@ -1,3 +1,6 @@
 pub mod d1_master_data;
 pub mod memory;
 pub mod worker_env;
+
+#[cfg(target_arch = "wasm32")]
+pub mod reading_services;
diff --git a/backend/client/src/adapters/reading_services.rs b/backend/client/src/adapters/reading_services.rs
new file mode 100644
--- /dev/null
+++ b/backend/client/src/adapters/reading_services.rs
@@ -0,0 +1,95 @@
+use crate::ports::ClientPorts;
+use crate::readings::intake::{
+    AdmissionError, ClefError, ClefInput, ClefPort, ClefReservation, D1IntakeAdmission,
+    GuardTurnstile, IntakeAdmission, IntakeService, KnownClefCharge, LimiterKey, NeuronBound,
+    WorkerClef,
+};
+use crate::readings::lifecycle::ReadingService;
+use crate::readings::store::SqlReadingStore;
+use crate::routes::readings::ReadingServices;
+use crate::security::turnstile::{TurnstileGuard, WorkerTurnstileTransport};
+use async_trait::async_trait;
+use serde_json::Value;
+use std::net::IpAddr;
+use std::sync::Arc;
+use worker::Env;
+
+const LIMITER_KEY_SECRET: &str = "READING_LIMITER_KEY";
+
+struct UnavailableAdmission;
+
+#[async_trait]
+impl IntakeAdmission for UnavailableAdmission {
+    async fn admit_ip(&self, _ip: IpAddr) -> Result<bool, AdmissionError> {
+        Err(AdmissionError)
+    }
+
+    async fn reserve_clef(
+        &self,
+        _limit: NeuronBound,
+    ) -> Result<Option<ClefReservation>, AdmissionError> {
+        Err(AdmissionError)
+    }
+
+    async fn settle_clef(
+        &self,
+        _reservation: ClefReservation,
+        _charge: KnownClefCharge,
+    ) -> Result<(), AdmissionError> {
+        Err(AdmissionError)
+    }
+}
+
+struct UnavailableClef;
+
+#[async_trait]
+impl ClefPort for UnavailableClef {
+    async fn invoke(&self, _input: ClefInput<'_>) -> Result<Value, ClefError> {
+        Err(ClefError::Unavailable)
+    }
+}
+
+pub fn from_env(env: &Env, ports: &ClientPorts) -> ReadingServices {
+    let (Ok(db), Ok(admission_db)) = (env.d1("DB"), env.d1("DB")) else {
+        return ReadingServices::default();
+    };
+    let store = Arc::new(SqlReadingStore::from_d1(db));
+    let admission: Arc<dyn IntakeAdmission> = match env
+        .secret(LIMITER_KEY_SECRET)
+        .ok()
+        .and_then(|v| LimiterKey::parse_hex(&v.to_string()))
+    {
+        Some(key) => Arc::new(D1IntakeAdmission::new(admission_db, key)),
+        None => Arc::new(UnavailableAdmission),
+    };
+    let clef: Arc<dyn ClefPort> = match env.ai("AI") {
+        Ok(ai) => Arc::new(WorkerClef::new(ai)),
+        Err(_) => Arc::new(UnavailableClef),
+    };
+    let turnstile = Arc::new(GuardTurnstile::new(
+        TurnstileGuard::new(Arc::new(WorkerTurnstileTransport)),
+        ports.clone(),
+    ));
+    ReadingServices {
+        intake: Some(Arc::new(IntakeService::new(
+            store.clone(),
+            admission,
+            turnstile,
+            clef,
+            ports.clock.clone(),
+        ))),
+        lifecycle: Some(Arc::new(ReadingService::new(store))),
+    }
+}
+
+pub async fn cleanup(env: &Env) -> worker::Result<()> {
+    let db = env
+        .d1("DB")
+        .map_err(|_| worker::Error::RustError("reading cleanup database unavailable".to_owned()))?;
+    let lifecycle = ReadingService::new(Arc::new(SqlReadingStore::from_d1(db)));
+    lifecycle
+        .cleanup()
+        .await
+        .map_err(|_| worker::Error::RustError("reading cleanup failed".to_owned()))?;
+    Ok(())
+}
diff --git a/backend/client/wrangler.toml b/backend/client/wrangler.toml
--- a/backend/client/wrangler.toml
+++ b/backend/client/wrangler.toml
@@ -10,6 +10,12 @@
 # no-store. No purge (D05/TODO-011). Repeated per env below because inheritance is not documented.
 [cache]
 enabled = true
+
+[ai]
+binding = "AI"
+
+[triggers]
+crons = ["*/15 * * * *"]
 
 [vars]
 ENVIRONMENT = "dev"
@@ -42,6 +48,12 @@
 [env.staging.cache]
 enabled = true
 
+[env.staging.ai]
+binding = "AI"
+
+[env.staging.triggers]
+crons = ["*/15 * * * *"]
+
 [env.staging.vars]
 ENVIRONMENT = "staging"
 ALLOWED_ORIGINS = "https://staging.maemorkratai.com,https://mmk-frontend-client.maemorkratai.workers.dev"
@@ -73,6 +85,12 @@
 [env.prod.cache]
 enabled = true
 
+[env.prod.ai]
+binding = "AI"
+
+[env.prod.triggers]
+crons = ["*/15 * * * *"]
+
 [env.prod.vars]
 ENVIRONMENT = "prod"
 ALLOWED_ORIGINS = "https://maemorkratai.com,https://www.maemorkratai.com"
```

## Green

Run `cargo test --locked -p backend-client --test spec_003b_http` and `cargo check --locked -p backend-client --target wasm32-unknown-unknown`. Expect three host tests and a successful wasm check. Wrangler binding documentation confirms that a real AI call from local development is remote. Use the separate Task 04 config for local smoke. [Workers AI bindings](https://developers.cloudflare.com/workers-ai/configuration/bindings/)
