---
model: sonnet
effort: medium
reason: "Exact edits and full new file supplied; touches the shared error envelope and the security middleware, so a careful mid-tier executor."
---

# Task 01: Error envelope `details`, `RELEASE_NOT_READY`, the upload cap and the store error mapping

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Never revert, stash, clean or reformat files outside this task's list. The working tree holds uncommitted work of other plans.

Paths are relative to `backend/`. Lean environment for every cargo command:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/src/error.rs`: `AppError.details`, `ErrorEnvelope.details`, `AppError::with_details`, `AppError::release_not_ready`, unit tests.
- [ ] `admin/src/config.rs`: `MAX_UPLOAD_BYTES`, `AppConfig::max_upload_bytes`.
- [ ] `admin/src/adapters/memory.rs`, `admin/src/adapters/worker_env.rs`: set `max_upload_bytes` in the `AppConfig` literals.
- [ ] `admin/src/middleware/security.rs`: `body_cap`, use it in the middleware, unit tests.
- [ ] New `admin/src/knowledge/http_error.rs` with `impl From<KnowledgeError> for AppError` and its tests; `pub mod http_error;` in `admin/src/knowledge/mod.rs`.
- [ ] Red, implement, green, standards check.

## 2. Harness
None. Unit tests sit next to the code.

## 3. Tests (write first)

### 3.1 Append to the existing `mod tests` of `admin/src/error.rs`
Insert these functions before the final closing `}` of `mod tests` (after `master_data_codes_match_the_admin_contract`):

```rust
    fn body_json(response: Response) -> serde_json::Value {
        let bytes = super::tests_support::block_on(axum::body::to_bytes(
            response.into_body(),
            1 << 16,
        ))
        .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[test]
    fn envelope_omits_details_when_none() {
        let json = body_json(AppError::not_found("Release not found.").into_response_with_request_id("r1"));
        assert_eq!(
            json,
            serde_json::json!({"request_id":"r1","code":"NOT_FOUND","message":"Release not found."})
        );
    }

    #[test]
    fn envelope_carries_typed_details() {
        let err = AppError::conflict("Revision is not current.")
            .with_details(serde_json::json!({"current_revision": 4}));
        assert_eq!(err.status, StatusCode::CONFLICT);
        let json = body_json(err.into_response_with_request_id("r2"));
        assert_eq!(json["code"], "CONFLICT");
        assert_eq!(json["details"], serde_json::json!({"current_revision": 4}));
    }

    #[test]
    fn release_not_ready_is_409_with_readiness_details() {
        let readiness = serde_json::json!({"readiness":{"complete":1,"missing":0,"unconfirmed":1,"issues":[]}});
        let err = AppError::release_not_ready(readiness.clone());
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(err.code, "RELEASE_NOT_READY");
        assert!(err.internal_detail.is_none());
        let response = err.into_response_with_request_id("r3");
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let json = body_json(response);
        assert_eq!(json["code"], "RELEASE_NOT_READY");
        assert_eq!(json["details"], readiness);
    }

    #[test]
    fn server_errors_carry_no_details() {
        let json = body_json(
            AppError::internal("SQLITE_ERROR secret").into_response_with_request_id("r4"),
        );
        assert!(json.get("details").is_none());
        assert!(!json.to_string().contains("SQLITE"));
    }
```

Also append this module at the very end of `admin/src/error.rs` (after the closing `}` of `mod tests`):

```rust
#[cfg(test)]
mod tests_support {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    pub(super) fn block_on<F: Future>(fut: F) -> F::Output {
        fn noop(_: *const ()) {}
        fn clone(ptr: *const ()) -> RawWaker {
            RawWaker::new(ptr, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut pinned = pin!(fut);
        loop {
            match pinned.as_mut().poll(&mut cx) {
                Poll::Ready(val) => return val,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }
}
```

### 3.2 Append to the end of `admin/src/middleware/security.rs`

```rust
#[cfg(test)]
mod tests {
    use super::body_cap;
    use crate::config::{AppConfig, Environment, MAX_UPLOAD_BYTES};
    use axum::http::Method;

    fn config() -> AppConfig {
        AppConfig {
            environment: Environment::Dev,
            allowed_origins: vec!["https://admin.example.test".to_string()],
            jwt_issuer: "issuer".to_string(),
            jwt_audience: "audience".to_string(),
            access_token_ttl_secs: 900,
            refresh_token_ttl_secs: 604_800,
            cookie_name: "rt".to_string(),
            max_body_bytes: 65_536,
            max_upload_bytes: MAX_UPLOAD_BYTES,
        }
    }

    #[test]
    fn upload_route_gets_the_two_mebibyte_cap() {
        assert_eq!(MAX_UPLOAD_BYTES, 2_097_152);
        let cfg = config();
        assert_eq!(
            body_cap(&cfg, &Method::PUT, "/v1/admin/knowledge/releases/r-1"),
            2_097_152
        );
    }

    #[test]
    fn every_other_route_keeps_the_default_cap() {
        let cfg = config();
        let cases = [
            (Method::POST, "/v1/admin/knowledge/releases/r-1"),
            (Method::GET, "/v1/admin/knowledge/releases/r-1"),
            (Method::DELETE, "/v1/admin/knowledge/releases/r-1"),
            (Method::PUT, "/v1/admin/knowledge/releases"),
            (Method::PUT, "/v1/admin/knowledge/releases/"),
            (Method::PUT, "/v1/admin/knowledge/releases/r-1/"),
            (Method::PUT, "/v1/admin/knowledge/releases/r-1/content"),
            (Method::POST, "/v1/admin/knowledge/releases/r-1/submit"),
            (Method::PUT, "/v1/admin/cards/the-fool"),
            (Method::PUT, "/v1/admin/knowledge/releasesX/r-1"),
        ];
        for (method, path) in cases {
            assert_eq!(body_cap(&cfg, &method, path), 65_536, "{method} {path}");
        }
    }
}
```

### 3.3 New file `admin/src/knowledge/http_error.rs` (tests module only first)
Create the file with the full content of section 5.6 below. Its `mod tests` is the test for this task; the code above it is the implementation. For the red step, create the file containing only this line followed by the `mod tests` block from section 5.6:

```rust
//! Placeholder for the red step; replaced by section 5.6.
```

and add `pub mod http_error;` to `admin/src/knowledge/mod.rs` (section 5.5).

## 4. Red (run before implementing)

```bash
cd backend && cargo test -p backend-admin --lib --locked -- error:: middleware::security:: knowledge::http_error:: 2>&1 | tail -30
```

Expected: FAIL to compile, with errors including `no method named `with_details` found for struct `AppError``, `no function or associated item named `release_not_ready``, `cannot find function `body_cap` in module `super``, `unresolved import `crate::config::MAX_UPLOAD_BYTES`` and, in `http_error.rs`, unresolved names (`StoreError`, `state_str`, `Diagnostic`) and `the trait `From<KnowledgeError>` is not implemented for `AppError``.

## 5. Implementation

### 5.1 `admin/src/error.rs`

Edit 1. Replace

```rust
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub request_id: String,
    pub code: String,
    pub message: String,
}
```

with

```rust
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub request_id: String,
    pub code: String,
    pub message: String,
    /// Typed machine-readable facts (current revision, active release, readiness report,
    /// validation diagnostics). Never release content, credentials or customer data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}
```

Edit 2. Replace

```rust
    pub internal_detail: Option<String>,
    pub clear_refresh_cookie: Option<String>,
}
```

with

```rust
    pub internal_detail: Option<String>,
    pub clear_refresh_cookie: Option<String>,
    /// Serialized as the envelope's `details`. Only client errors set it. Boxed so
    /// `AppError` stays under clippy's `result_large_err` limit (128 bytes).
    pub details: Option<Box<Value>>,
}
```

Edit 3 (replace all, 8 occurrences). Replace every occurrence of the line

```rust
            clear_refresh_cookie: None,
```

(12 leading spaces) with the two lines

```rust
            clear_refresh_cookie: None,
            details: None,
```

Edit 4. Replace

```rust
            clear_refresh_cookie: Some(set_cookie_header),
```

with

```rust
            clear_refresh_cookie: Some(set_cookie_header),
            details: None,
```

After edits 3 and 4, `grep -c "details: None," admin/src/error.rs` prints `9`.

Edit 5. Replace

```rust
    /// 405 `METHOD_NOT_ALLOWED` (D15). axum adds the `Allow` header.
```

with

```rust
    /// 409 `RELEASE_NOT_READY` (D58): the publication readiness check failed. `details` is
    /// `{"readiness":{complete,missing,unconfirmed,issues}}`.
    pub fn release_not_ready(details: Value) -> Self {
        Self::client_error(
            StatusCode::CONFLICT,
            "RELEASE_NOT_READY",
            "Release is not ready for publication.".to_string(),
        )
        .with_details(details)
    }

    /// Attaches typed `details` to a client error. Callers pass allow-listed values only.
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(Box::new(details));
        self
    }

    /// 405 `METHOD_NOT_ALLOWED` (D15). axum adds the `Allow` header.
```

Edit 6. Replace

```rust
            Json(ErrorEnvelope {
                request_id: request_id.to_string(),
                code: self.code.to_string(),
                message: self.public_message,
            }),
```

with

```rust
            Json(ErrorEnvelope {
                request_id: request_id.to_string(),
                code: self.code.to_string(),
                message: self.public_message,
                details: self.details.map(|d| *d),
            }),
```

`Response`, `header` and `StatusCode` reach `mod tests` through its existing `use super::*;`; add no import there.

### 5.2 `admin/src/config.rs`

Replace

```rust
#[derive(Debug, Clone)]
pub struct AppConfig {
```

with

```rust
/// Body cap of `PUT /v1/admin/knowledge/releases/{id}` (D54): 2 MiB. Every other route
/// keeps `AppConfig::max_body_bytes`.
pub const MAX_UPLOAD_BYTES: usize = 2_097_152;

#[derive(Debug, Clone)]
pub struct AppConfig {
```

and replace

```rust
    pub max_body_bytes: usize,
}
```

with

```rust
    pub max_body_bytes: usize,
    /// Cap of the release upload route only (`middleware::security::body_cap`).
    pub max_upload_bytes: usize,
}
```

### 5.3 `admin/src/adapters/memory.rs`

Replace

```rust
                max_body_bytes: 65_536,
```

with

```rust
                max_body_bytes: 65_536,
                max_upload_bytes: crate::config::MAX_UPLOAD_BYTES,
```

### 5.4 `admin/src/adapters/worker_env.rs`

Replace (inside `load_config`, the `Ok(AppConfig { .. })` literal)

```rust
            cookie_name,
            max_body_bytes,
        })
```

with

```rust
            cookie_name,
            max_body_bytes,
            max_upload_bytes: crate::config::MAX_UPLOAD_BYTES,
        })
```

The upload cap is a fixed value, not an environment variable: the spec fixes 2,097,152 bytes.

### 5.5 `admin/src/knowledge/mod.rs`

Insert one line directly before `pub mod model;`, the first module line p3 left (p3's file lists `model`, `reading_model`, `rules`, `sql`, `sql_store`, `store` and the `#[cfg(test)] test_support`). rustfmt keeps `mod` lines sorted alphabetically (`cargo fmt --all --check` fails otherwise), so the line goes at its sorted position, not at the end.

```rust
pub mod http_error;
```

If p3 created `admin/src/knowledge.rs` instead of `admin/src/knowledge/mod.rs`, insert the line at its sorted position there. If neither file exists, stop and report (Preflight failure).

### 5.6 New file `admin/src/knowledge/http_error.rs` (full content)

```rust
//! The one place where a knowledge store failure becomes an HTTP error (battleground
//! `01_ENVELOPE_CAP_ERRORS`, option B). The match is exhaustive with no wildcard arm, so a
//! new `StoreError` variant fails the build until it is mapped here. `details` carries
//! allow-listed facts only: revisions, the active pointer, readiness counts and diagnostic
//! locations. Never release content, field values or customer data.

use crate::error::AppError;
use crate::knowledge::store::KnowledgeError;
use backend_engine_a::knowledge::{Diagnostic, DiagnosticCode, PublicationReport};
use backend_knowledge_store::error::StoreError;
use backend_knowledge_store::release::{Active, ReleaseState};
use serde_json::{json, Value};

/// Wire name of a release state.
pub fn state_str(state: &ReleaseState) -> &'static str {
    match state {
        ReleaseState::Draft => "draft",
        ReleaseState::InReview => "in_review",
        ReleaseState::Published => "published",
    }
}

/// Wire name of a diagnostic code.
pub fn diagnostic_code(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::InvalidValue => "invalid_value",
        DiagnosticCode::DuplicateKey => "duplicate_key",
        DiagnosticCode::InvalidReference => "invalid_reference",
        DiagnosticCode::Missing => "missing",
        DiagnosticCode::Unconfirmed => "unconfirmed",
    }
}

/// `[{code, record, field}]`. Records and fields are schema paths; the validator never puts
/// submitted values into them.
pub fn diagnostics_json(diagnostics: &[Diagnostic]) -> Value {
    Value::Array(
        diagnostics
            .iter()
            .map(|d| json!({"code": diagnostic_code(d.code), "record": d.record, "field": d.field}))
            .collect(),
    )
}

/// `{complete, missing, unconfirmed, issues}`, used by the read response and by the
/// `RELEASE_NOT_READY` details, so both show the same report.
pub fn readiness_json(report: &PublicationReport) -> Value {
    json!({
        "complete": report.complete,
        "missing": report.missing,
        "unconfirmed": report.unconfirmed,
        "issues": diagnostics_json(&report.issues),
    })
}

/// `{release_id | null, generation}`.
pub fn active_json(active: &Active) -> Value {
    json!({
        "release_id": active.release_id.as_ref().map(|id| id.as_str().to_string()),
        "generation": active.generation,
    })
}

fn store_error(err: StoreError) -> AppError {
    match err {
        StoreError::MissingRelease => AppError::not_found("Release not found."),
        StoreError::ReleaseIdMismatch => AppError::validation_failed(
            "Field `release_id` must equal the release ID in the path.",
        ),
        StoreError::MissingSource => AppError::validation_failed(
            "Query parameter `source` names a release that does not exist.",
        ),
        StoreError::InvalidKnowledge(diagnostics) => {
            AppError::validation_failed("Release JSON failed validation.")
                .with_details(json!({"diagnostics": diagnostics_json(&diagnostics)}))
        }
        StoreError::StaleRevision { current } => {
            AppError::conflict("Revision is not current.")
                .with_details(json!({"current_revision": current}))
        }
        StoreError::StaleActive {
            active,
            current_revision,
        } => AppError::conflict("The active release changed.").with_details(
            json!({"current_revision": current_revision, "active": active_json(&active)}),
        ),
        StoreError::WrongState(state) => {
            AppError::conflict("The release state does not allow this operation.")
                .with_details(json!({"state": state_str(&state)}))
        }
        StoreError::InvalidConfirmation => AppError::validation_failed(
            "The confirmation selection or review reference is empty, duplicated or invalid.",
        ),
        StoreError::UnconfirmableField => {
            AppError::conflict("A selected record or group is unknown or has no value to confirm.")
        }
        StoreError::NotReady(report) => {
            AppError::release_not_ready(json!({"readiness": readiness_json(&report)}))
        }
        StoreError::NeverPublished => {
            AppError::conflict("The rollback target was never published.")
        }
        StoreError::Corrupt => AppError::internal("knowledge release failed verification"),
    }
}

impl From<KnowledgeError> for AppError {
    fn from(err: KnowledgeError) -> Self {
        match err {
            KnowledgeError::Store(store) => store_error(store),
            KnowledgeError::Infra(app) => app,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use backend_engine_a::knowledge::ReleaseId;

    fn map(err: StoreError) -> AppError {
        AppError::from(KnowledgeError::Store(err))
    }

    fn report() -> PublicationReport {
        PublicationReport {
            complete: 311,
            missing: 0,
            unconfirmed: 1,
            issues: vec![Diagnostic::new(
                DiagnosticCode::Unconfirmed,
                "base_rows/the-fool/work",
                "score",
            )],
        }
    }

    #[test]
    fn every_store_error_has_its_status_code_and_details() {
        let a: ReleaseId = "rel-a".parse().unwrap();
        let cases: Vec<(StoreError, StatusCode, &str, Option<Value>)> = vec![
            (StoreError::MissingRelease, StatusCode::NOT_FOUND, "NOT_FOUND", None),
            (
                StoreError::ReleaseIdMismatch,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::MissingSource,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::InvalidKnowledge(vec![Diagnostic::new(
                    DiagnosticCode::InvalidValue,
                    "base_rows/0/score",
                    "score",
                )]),
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                Some(json!({"diagnostics":[{"code":"invalid_value","record":"base_rows/0/score","field":"score"}]})),
            ),
            (
                StoreError::StaleRevision { current: 4 },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision": 4})),
            ),
            (
                StoreError::StaleActive {
                    active: Active {
                        release_id: Some(a.clone()),
                        generation: 7,
                    },
                    current_revision: 3,
                },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision":3,"active":{"release_id":"rel-a","generation":7}})),
            ),
            (
                StoreError::StaleActive {
                    active: Active {
                        release_id: None,
                        generation: 0,
                    },
                    current_revision: 2,
                },
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"current_revision":2,"active":{"release_id":null,"generation":0}})),
            ),
            (
                StoreError::WrongState(ReleaseState::InReview),
                StatusCode::CONFLICT,
                "CONFLICT",
                Some(json!({"state":"in_review"})),
            ),
            (
                StoreError::InvalidConfirmation,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                None,
            ),
            (
                StoreError::UnconfirmableField,
                StatusCode::CONFLICT,
                "CONFLICT",
                None,
            ),
            (
                StoreError::NotReady(report()),
                StatusCode::CONFLICT,
                "RELEASE_NOT_READY",
                Some(json!({"readiness":{"complete":311,"missing":0,"unconfirmed":1,"issues":[{"code":"unconfirmed","record":"base_rows/the-fool/work","field":"score"}]}})),
            ),
            (
                StoreError::NeverPublished,
                StatusCode::CONFLICT,
                "CONFLICT",
                None,
            ),
            (
                StoreError::Corrupt,
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                None,
            ),
        ];
        for (err, status, code, details) in cases {
            let label = format!("{err:?}");
            let app = map(err);
            assert_eq!(app.status, status, "{label}");
            assert_eq!(app.code, code, "{label}");
            assert_eq!(app.details.map(|d| *d), details, "{label}");
        }
    }

    #[test]
    fn corrupt_store_keeps_its_cause_out_of_the_public_message() {
        let app = map(StoreError::Corrupt);
        assert!(app.internal_detail.is_some());
        assert!(!app.public_message.contains("verification"));
    }

    #[test]
    fn infra_errors_pass_through_unchanged() {
        let app = AppError::from(KnowledgeError::Infra(AppError::service_unavailable(
            "D1 down",
        )));
        assert_eq!(app.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(app.code, "SERVICE_UNAVAILABLE");
        assert!(app.details.is_none());
    }

    #[test]
    fn wire_names_of_states() {
        assert_eq!(state_str(&ReleaseState::Draft), "draft");
        assert_eq!(state_str(&ReleaseState::InReview), "in_review");
        assert_eq!(state_str(&ReleaseState::Published), "published");
    }
}
```

`StoreError` must implement `Debug` (used by `format!("{err:?}")`). If p1's `StoreError` does not derive `Debug`, stop and report (it is a Shared Contract error type and every error type in this workspace derives `Debug`).

### 5.7 `admin/src/middleware/security.rs`

Edit 1. Replace

```rust
use crate::error::AppError;
use crate::ports::AppPorts;
```

with

```rust
use crate::config::AppConfig;
use crate::error::AppError;
use crate::ports::AppPorts;
```

Edit 2. Replace

```rust
    // Enforce early Content-Length cap and body byte cap before handlers run.
    let max_bytes = ports.config.max_body_bytes;
```

with

```rust
    // Enforce early Content-Length cap and body byte cap before handlers run. Only the
    // release upload route gets the 2 MiB cap (D54).
    let max_bytes = body_cap(&ports.config, &method, req.uri().path());
```

Edit 3. Insert this function directly above `fn is_state_changing(method: &Method) -> bool {`:

```rust
const RELEASE_UPLOAD_PREFIX: &str = "/v1/admin/knowledge/releases/";

/// Body cap for one request: `max_upload_bytes` for `PUT /v1/admin/knowledge/releases/{id}`
/// (exactly one non-empty path segment after `releases/`), `max_body_bytes` otherwise.
pub fn body_cap(config: &AppConfig, method: &Method, path: &str) -> usize {
    let is_upload = *method == Method::PUT
        && path
            .strip_prefix(RELEASE_UPLOAD_PREFIX)
            .is_some_and(|id| !id.is_empty() && !id.contains('/'));
    if is_upload {
        config.max_upload_bytes
    } else {
        config.max_body_bytes
    }
}

```

## 6. Green + Standards Check

```bash
cd backend && cargo test -p backend-admin --lib --locked -- error:: middleware::security:: knowledge::http_error:: 2>&1 | tail -30
cargo test -p backend-admin --locked 2>&1 | grep -E "^test result|FAILED|panicked" | head -40
cargo fmt --all && cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
```

Expected: the targeted run reports `test result: ok` with these new tests passing: `envelope_omits_details_when_none`, `envelope_carries_typed_details`, `release_not_ready_is_409_with_readiness_details`, `server_errors_carry_no_details`, `upload_route_gets_the_two_mebibyte_cap`, `every_other_route_keeps_the_default_cap`, `every_store_error_has_its_status_code_and_details`, `corrupt_store_keeps_its_cause_out_of_the_public_message`, `infra_errors_pass_through_unchanged`, `wire_names_of_states`. The whole `backend-admin` suite stays green (no existing test changes: the envelope serializes exactly as before when `details` is `None`). `cargo fmt --all --check` and both clippy runs report no error. Run `cargo fmt` twice if the first check still reports a diff (code-standards).
