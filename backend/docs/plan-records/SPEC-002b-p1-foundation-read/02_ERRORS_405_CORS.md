---
model: sonnet
effort: medium
reason: "Small exact edits to error.rs, health.rs, lib.rs and security.rs with full test code."
---

# Task 02: Contract error codes, 405/404 fallbacks on every admin route, CORS methods

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Add the tests (section 3) to `admin/src/error.rs` and `admin/src/routes/health.rs`
- [ ] Red
- [ ] Add the constructors to `admin/src/error.rs`, the fallbacks to `admin/src/routes/health.rs`, the `method_not_allowed_fallback` to `admin/src/lib.rs`, the method list to `admin/src/middleware/security.rs`
- [ ] Green, standards check

## 2. Harness
None (the tests use `MemoryStore` and `tower::ServiceExt::oneshot`, both already available to unit tests).

## 3. Tests

### File: `admin/src/error.rs`
Inside the existing `#[cfg(test)] mod tests { ... }`, after the test `internal_error_never_exposes_internal_detail`, add:
```rust
    #[test]
    fn master_data_codes_match_the_admin_contract() {
        let cases = [
            (
                AppError::validation_failed("Field `name` violates rule `not_blank`."),
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
            ),
            (
                AppError::invalid_reference("A referenced record does not exist."),
                StatusCode::BAD_REQUEST,
                "INVALID_REFERENCE",
            ),
            (
                AppError::not_found("Resource not found."),
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
            ),
            (
                AppError::conflict("A record with this key already exists."),
                StatusCode::CONFLICT,
                "CONFLICT",
            ),
            (
                AppError::method_not_allowed(),
                StatusCode::METHOD_NOT_ALLOWED,
                "METHOD_NOT_ALLOWED",
            ),
        ];
        for (err, status, code) in cases {
            assert_eq!(err.status, status);
            assert_eq!(err.code, code);
            assert!(err.internal_detail.is_none());
            let response = err.into_response_with_request_id("req-1");
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
```

### File: `admin/src/routes/health.rs`
Append at the end of the file:
```rust
#[cfg(test)]
mod tests {
    use crate::adapters::memory::MemoryStore;
    use crate::build_router;
    use crate::config::Environment;
    use axum::body::Body;
    use axum::http::{header, Method, Request, StatusCode};
    use axum::Router;
    use serde_json::Value;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    use tower::ServiceExt;

    fn block_on<F: Future>(fut: F) -> F::Output {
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

    fn app() -> Router {
        build_router(MemoryStore::new("pepper", "a2VrLWZvci10ZXN0cw==").into_ports(Environment::Staging))
    }

    fn call(method: Method, path: &str, origin: Option<&str>) -> (StatusCode, axum::http::HeaderMap, Value) {
        block_on(async {
            let mut builder = Request::builder().method(method).uri(path);
            if let Some(origin) = origin {
                builder = builder.header(header::ORIGIN, origin);
            }
            let res = app()
                .oneshot(builder.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let headers = res.headers().clone();
            let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
            let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, headers, body)
        })
    }

    #[test]
    fn wrong_method_on_a_known_path_is_405_with_allow_and_envelope() {
        let cases = [
            (Method::POST, "/v1/me", "GET"),
            (Method::POST, "/health", "GET"),
            (Method::DELETE, "/.well-known/jwks.json", "GET"),
            (Method::GET, "/v1/auth/login", "POST"),
            (Method::GET, "/v1/auth/refresh", "POST"),
            (Method::PUT, "/v1/auth/logout", "POST"),
            (Method::GET, "/v1/admin/auth/keys/rotate", "POST"),
        ];
        for (method, path, allowed) in cases {
            let (status, headers, body) = call(method.clone(), path, None);
            assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
            let allow = headers[header::ALLOW].to_str().unwrap();
            assert!(allow.contains(allowed), "{method} {path}: Allow={allow}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{method} {path}");
            assert_eq!(body["code"], "METHOD_NOT_ALLOWED", "{method} {path}");
            assert!(!body["request_id"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn unknown_path_is_404_whatever_the_method() {
        for method in [Method::GET, Method::POST, Method::PUT, Method::DELETE] {
            let (status, headers, body) = call(method.clone(), "/v1/admin/nope", None);
            assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert_eq!(body["code"], "NOT_FOUND");
        }
    }

    #[test]
    fn preflight_allows_put_and_delete_for_allowed_origins_only() {
        let (status, headers, _) =
            call(Method::OPTIONS, "/v1/me", Some("https://admin.maemorkratai.test"));
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            headers[header::ACCESS_CONTROL_ALLOW_METHODS],
            "GET, POST, PUT, DELETE, OPTIONS"
        );
        let (status, headers, _) = call(Method::OPTIONS, "/v1/me", Some("https://evil.example"));
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(headers.get(header::ACCESS_CONTROL_ALLOW_METHODS).is_none());
    }
}
```
`a2VrLWZvci10ZXN0cw==` is any base64 string; these routes never decrypt keys.

## 4. Red
```bash
cargo test -p backend-admin --lib
```
Expected: FAIL to compile with `error[E0599]: no function or associated item named `validation_failed` found for struct `AppError`` (and the same for `invalid_reference`, `not_found`, `conflict`, `method_not_allowed`). Comment out the `master_data_codes_match_the_admin_contract` test temporarily to see the routing tests run: `wrong_method_on_a_known_path_is_405_with_allow_and_envelope` and `preflight_allows_put_and_delete_for_allowed_origins_only` FAIL (axum's default 405 has an empty body, so `body["code"]` is `null`; the method list is `GET, POST, OPTIONS`), `unknown_path_is_404_whatever_the_method` passes. Restore the test before implementing.

## 5. Implementation

### File: `admin/src/error.rs`
Inside `impl AppError`, directly after `pub fn forbidden(...) { ... }`, add:
```rust
    fn client_error(status: StatusCode, code: &'static str, message: String) -> Self {
        Self {
            status,
            code,
            public_message: message,
            internal_detail: None,
            clear_refresh_cookie: None,
        }
    }

    /// 400 `VALIDATION_FAILED` (admin contract v0.3.0). The message names the field and
    /// the rule, never the submitted value.
    pub fn validation_failed(message: impl Into<String>) -> Self {
        Self::client_error(StatusCode::BAD_REQUEST, "VALIDATION_FAILED", message.into())
    }

    /// 400 `INVALID_REFERENCE`: a card, category or love-status key does not exist.
    pub fn invalid_reference(message: impl Into<String>) -> Self {
        Self::client_error(StatusCode::BAD_REQUEST, "INVALID_REFERENCE", message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::client_error(StatusCode::NOT_FOUND, "NOT_FOUND", message.into())
    }

    /// 409 `CONFLICT`: duplicate key on create, referenced record on delete, or a card `art`
    /// change while the card has an art entry.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::client_error(StatusCode::CONFLICT, "CONFLICT", message.into())
    }

    /// 405 `METHOD_NOT_ALLOWED` (D15). axum adds the `Allow` header.
    pub fn method_not_allowed() -> Self {
        Self::client_error(
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
            "Method not allowed for this resource.".to_string(),
        )
    }
```

### File: `admin/src/routes/health.rs`
Replace the whole `pub async fn fallback_not_found(...) { ... }` function with:
```rust
pub async fn fallback_not_found(Extension(req_id): Extension<RequestId>) -> Response {
    AppError::not_found("Resource not found.").into_response_with_request_id(&req_id.0)
}

/// D15: a known path called with a method it does not serve. axum adds the `Allow` header
/// from the route's method router after this handler returns.
pub async fn fallback_method_not_allowed(Extension(req_id): Extension<RequestId>) -> Response {
    AppError::method_not_allowed().into_response_with_request_id(&req_id.0)
}
```
Then change the import line `use axum::http::StatusCode;` only if the compiler reports it unused (it stays used by `get_health`).

### File: `admin/src/lib.rs`
Replace `use crate::routes::health::{fallback_not_found, get_health};` with:
```rust
use crate::routes::health::{fallback_method_not_allowed, fallback_not_found, get_health};
```
and replace the line `        .fallback(fallback_not_found)` with:
```rust
        // Must come after every `.route(...)` and `.merge(...)`: it covers the routes registered so far.
        .method_not_allowed_fallback(fallback_method_not_allowed)
        .fallback(fallback_not_found)
```

### File: `admin/src/middleware/security.rs`
Replace `HeaderValue::from_static("GET, POST, OPTIONS"),` with:
```rust
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
```

## 6. Green + standards check
```bash
cargo test -p backend-admin
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: the 4 new tests pass (`master_data_codes_match_the_admin_contract` plus the 3 routing tests); `spec_001_scenarios` still passes all its tests; fmt, clippy and `make check` clean.
