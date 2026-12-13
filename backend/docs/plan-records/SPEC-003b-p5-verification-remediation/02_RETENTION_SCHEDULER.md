---
model: sonnet
effort: medium
---

# Drain expired data and report progress

Read [00_OVERVIEW.md](00_OVERVIEW.md) first. Apply the tasks in manifest order.

## Harness and tests

Apply the test patch. For red only, create `client/src/readings/retention.rs` with this exact content.

```rust
#[cfg(test)]
mod tests;
```

```diff
diff --git a/client/src/readings.rs b/client/src/readings.rs
index 9e9be78..0370bd6 100644
--- a/client/src/readings.rs
+++ b/client/src/readings.rs
@@ -1,3 +1,6 @@
 pub mod intake;
 pub mod lifecycle;
 pub mod store;
+
+#[cfg(any(test, target_arch = "wasm32"))]
+pub(crate) mod retention;
diff --git a/client/src/readings/retention/tests.rs b/client/src/readings/retention/tests.rs
new file mode 100644
index 0000000..405fbc2
--- /dev/null
+++ b/client/src/readings/retention/tests.rs
@@ -0,0 +1,44 @@
+use super::*;
+use std::cell::Cell;
+use std::future::ready;
+
+#[test]
+fn streams_bound_work_and_report_only_committed_counts() {
+    let rt = tokio::runtime::Builder::new_current_thread()
+        .build()
+        .unwrap();
+    rt.block_on(async {
+        for stream in [PurgeStream::Pending, PurgeStream::Readings] {
+            let limit = stream.limit();
+            let counts = drain(stream, || ready(Ok::<_, ()>(limit)), || 0.0).await;
+            assert_eq!(counts.outcome, Outcome::Saturated);
+            assert_eq!((counts.passes, counts.removed), (8, 8 * limit));
+
+            let mut results = [Ok(limit), Err(())].into_iter();
+            let counts = drain(stream, || ready(results.next().unwrap()), || 0.0).await;
+            assert_eq!(counts.outcome, Outcome::Failed);
+            assert_eq!((counts.passes, counts.removed), (2, limit));
+
+            let clock = Cell::new(0.0);
+            let counts = drain(
+                stream,
+                || {
+                    clock.set(10_000.0);
+                    ready(Ok::<_, ()>(limit))
+                },
+                || clock.get(),
+            )
+            .await;
+            assert_eq!(counts.outcome, Outcome::Saturated);
+            assert_eq!((counts.passes, counts.removed), (1, limit));
+
+            let counts = drain(stream, || ready(Ok::<_, ()>(1)), || 0.0).await;
+            assert_eq!(counts.outcome, Outcome::Drained);
+            assert_eq!((counts.passes, counts.removed), (1, 1));
+        }
+        assert_eq!(
+            Summary::unavailable().fields(PurgeStream::Readings),
+            json!({"operation":"cleanup_readings","outcome":"failed","passes":0,"removed":0})
+        );
+    });
+}
```

## Red

Run `cargo test --locked -p backend-client --lib streams_bound_work_and_report_only_committed_counts`. Expect missing `drain` and `Outcome`. Remove the temporary `client/src/readings/retention.rs` stub before Step 3.

## Implementation

```diff
diff --git a/client/src/adapters/reading_services.rs b/client/src/adapters/reading_services.rs
index 444d257..4c73db5 100644
--- a/client/src/adapters/reading_services.rs
+++ b/client/src/adapters/reading_services.rs
@@ -82,15 +82,24 @@ pub fn from_env(env: &Env, ports: &ClientPorts) -> ReadingServices {
     }
 }
 
-pub async fn cleanup(env: &Env) -> worker::Result<()> {
-    let db = env
+pub async fn cleanup(env: &Env) {
+    use crate::readings::retention::{drain, Summary};
+    use wasm_bindgen::prelude::*;
+
+    #[wasm_bindgen]
+    extern "C" {
+        #[wasm_bindgen(js_namespace = performance, js_name = now)]
+        fn monotonic_millis() -> f64;
+    }
+    let service = env
         .d1("DB")
-        .map_err(|_| worker::Error::RustError("reading cleanup database unavailable".to_owned()))?;
-    let lifecycle = ReadingService::new(Arc::new(SqlReadingStore::from_d1(db)));
-    let pending = lifecycle.cleanup(PurgeStream::Pending).await;
-    let readings = lifecycle.cleanup(PurgeStream::Readings).await;
-    pending
-        .and(readings)
-        .map_err(|_| worker::Error::RustError("reading cleanup failed".to_owned()))?;
-    Ok(())
+        .ok()
+        .map(|db| ReadingService::new(Arc::new(SqlReadingStore::from_d1(db))));
+    for stream in [PurgeStream::Readings, PurgeStream::Pending] {
+        let summary = match &service {
+            Some(service) => drain(stream, || service.cleanup(stream), monotonic_millis).await,
+            None => Summary::unavailable(),
+        };
+        crate::reading_event::write(summary.fields(stream));
+    }
 }
diff --git a/client/src/lib.rs b/client/src/lib.rs
index fc49741..550acc1 100644
--- a/client/src/lib.rs
+++ b/client/src/lib.rs
@@ -4,6 +4,7 @@ pub mod error;
 pub mod master_data;
 pub mod middleware;
 pub mod ports;
+pub mod reading_event;
 pub mod readings;
 pub mod routes;
 pub mod security;
@@ -82,8 +83,6 @@ async fn fetch(
 #[event(scheduled)]
 async fn scheduled(_event: worker::ScheduledEvent, env: Env, context: worker::ScheduleContext) {
     context.wait_until(async move {
-        if adapters::reading_services::cleanup(&env).await.is_err() {
-            worker::console_error!("reading cleanup failed; the next scheduled pass can retry");
-        }
+        adapters::reading_services::cleanup(&env).await;
     });
 }
diff --git a/client/src/reading_event.rs b/client/src/reading_event.rs
new file mode 100644
index 0000000..f03629d
--- /dev/null
+++ b/client/src/reading_event.rs
@@ -0,0 +1,41 @@
+use crate::middleware::security::RequestId;
+use serde::Serialize;
+use serde_json::{json, Value};
+
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
+#[serde(rename_all = "snake_case")]
+pub enum ReadingEvent {
+    Inaccessible,
+    TurnstileRefused,
+    TurnstileError,
+    IpLimit,
+    BudgetExhausted,
+    BillingUnverified,
+    AdmissionFailure,
+    ProviderTimeout,
+    ProviderFailure,
+}
+
+impl ReadingEvent {
+    fn operation(self) -> &'static str {
+        match self {
+            Self::Inaccessible => "saved_reading",
+            _ => "intake",
+        }
+    }
+}
+
+pub fn emit_http(event: ReadingEvent, request_id: &RequestId) {
+    write(json!({
+        "operation": event.operation(),
+        "outcome": event,
+        "request_id": request_id.0,
+    }));
+}
+
+pub(crate) fn write(fields: Value) {
+    #[cfg(target_arch = "wasm32")]
+    worker::console_log!("{}", fields);
+    #[cfg(not(target_arch = "wasm32"))]
+    println!("{fields}");
+}
diff --git a/client/src/readings/retention.rs b/client/src/readings/retention.rs
new file mode 100644
index 0000000..8349c1b
--- /dev/null
+++ b/client/src/readings/retention.rs
@@ -0,0 +1,78 @@
+use super::store::PurgeStream;
+use serde::Serialize;
+use serde_json::{json, Value};
+use std::future::Future;
+
+const PASSES: u8 = 8;
+const TIME_BUDGET_MS: f64 = 10_000.0;
+
+#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
+#[serde(rename_all = "snake_case")]
+pub(crate) enum Outcome {
+    Drained,
+    Saturated,
+    Failed,
+}
+
+pub(crate) struct Summary {
+    pub outcome: Outcome,
+    pub passes: u8,
+    pub removed: u32,
+}
+
+impl Summary {
+    pub(crate) fn fields(&self, stream: PurgeStream) -> Value {
+        let operation = match stream {
+            PurgeStream::Pending => "cleanup_pending",
+            PurgeStream::Readings => "cleanup_readings",
+        };
+        json!({"operation": operation, "outcome": self.outcome, "passes": self.passes, "removed": self.removed})
+    }
+
+    pub(crate) fn unavailable() -> Self {
+        Self {
+            outcome: Outcome::Failed,
+            passes: 0,
+            removed: 0,
+        }
+    }
+}
+
+pub(crate) async fn drain<F, E>(
+    stream: PurgeStream,
+    mut purge: impl FnMut() -> F,
+    now_ms: impl Fn() -> f64,
+) -> Summary
+where
+    F: Future<Output = Result<u32, E>>,
+{
+    let start = now_ms();
+    let mut summary = Summary {
+        outcome: Outcome::Saturated,
+        passes: 0,
+        removed: 0,
+    };
+    while summary.passes < PASSES {
+        summary.passes += 1;
+        match purge().await {
+            Ok(count) => {
+                summary.removed += count;
+                if count < stream.limit() {
+                    summary.outcome = Outcome::Drained;
+                    break;
+                }
+            }
+            Err(_) => {
+                summary.outcome = Outcome::Failed;
+                break;
+            }
+        }
+        if now_ms() - start >= TIME_BUDGET_MS {
+            break;
+        }
+    }
+    summary
+}
+
+#[cfg(test)]
+mod tests;
diff --git a/client/wrangler.toml b/client/wrangler.toml
index d995499..a59827b 100644
--- a/client/wrangler.toml
+++ b/client/wrangler.toml
@@ -15,7 +15,7 @@ enabled = true
 binding = "AI"
 
 [triggers]
-crons = ["*/15 * * * *"]
+crons = ["*/5 * * * *"]
 
 [vars]
 ENVIRONMENT = "dev"
@@ -52,7 +52,7 @@ enabled = true
 binding = "AI"
 
 [env.staging.triggers]
-crons = ["*/15 * * * *"]
+crons = ["*/5 * * * *"]
 
 [env.staging.vars]
 ENVIRONMENT = "staging"
@@ -89,7 +89,7 @@ enabled = true
 binding = "AI"
 
 [env.prod.triggers]
-crons = ["*/15 * * * *"]
+crons = ["*/5 * * * *"]
 
 [env.prod.vars]
 ENVIRONMENT = "prod"
```

## Green and standards

Run `cargo test --locked -p backend-client --lib streams_bound_work_and_report_only_committed_counts`. Expect one pass for the time and pass caps, separately bounded streams, counts and partial failure. Run the standards in the overview.
