use crate::error::AppError;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Serialize;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    d1: &'static str,
    r2: &'static str,
}

#[axum::debug_handler]
pub async fn get_health(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
) -> Response {
    if let Err(err) = ports.repo.health_check_db().await {
        return err.into_response_with_request_id(&req_id.0);
    }
    if let Err(err) = ports.storage.check_r2_bindings().await {
        return err.into_response_with_request_id(&req_id.0);
    }

    (
        StatusCode::OK,
        Json(HealthResponse {
            status: "ok",
            d1: "ok",
            r2: "ok",
        }),
    )
        .into_response()
}

pub async fn fallback_not_found(Extension(req_id): Extension<RequestId>) -> Response {
    AppError::not_found("Resource not found.").into_response_with_request_id(&req_id.0)
}

/// D15: a known path called with a method it does not serve. axum adds the `Allow` header
/// from the route's method router after this handler returns.
pub async fn fallback_method_not_allowed(Extension(req_id): Extension<RequestId>) -> Response {
    AppError::method_not_allowed().into_response_with_request_id(&req_id.0)
}

#[cfg(test)]
mod tests {
    use crate::adapters::memory::MemoryStore;
    use crate::config::Environment;
    use crate::router_for_path;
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

    fn app(path: &str) -> Router {
        router_for_path(
            path,
            MemoryStore::new("pepper", "a2VrLWZvci10ZXN0cw==").into_ports(Environment::Staging),
        )
    }

    fn call(
        method: Method,
        path: &str,
        origin: Option<&str>,
    ) -> (StatusCode, axum::http::HeaderMap, Value) {
        block_on(async {
            let mut builder = Request::builder().method(method).uri(path);
            if let Some(origin) = origin {
                builder = builder.header(header::ORIGIN, origin);
            }
            let res = app(path)
                .oneshot(builder.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let headers = res.headers().clone();
            let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
                .await
                .unwrap();
            let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, headers, body)
        })
    }

    #[test]
    fn upload_dispatch_keeps_auth_cors_and_fallbacks() {
        let origin = "https://admin.maemorkratai.test";
        let path = "/v1/admin/knowledge/uploads/job/parts/0";
        for (method, path, expected) in [
            (
                Method::GET,
                "/v1/admin/knowledge/uploads",
                StatusCode::UNAUTHORIZED,
            ),
            (Method::PUT, path, StatusCode::UNAUTHORIZED),
            (
                Method::POST,
                "/v1/admin/knowledge/uploads/job/advance",
                StatusCode::UNAUTHORIZED,
            ),
            (Method::OPTIONS, path, StatusCode::NO_CONTENT),
            (Method::GET, path, StatusCode::METHOD_NOT_ALLOWED),
            (
                Method::GET,
                "/v1/admin/knowledge/uploads/job/unknown",
                StatusCode::NOT_FOUND,
            ),
        ] {
            let (status, headers, _) = call(method, path, Some(origin));
            assert_eq!(status, expected);
            assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
            if expected != StatusCode::NO_CONTENT {
                assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            }
        }
        assert_eq!(
            call(Method::PUT, path, Some("https://evil.example")).0,
            StatusCode::FORBIDDEN
        );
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
            assert_eq!(
                headers[header::CACHE_CONTROL],
                "no-store",
                "{method} {path}"
            );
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
        let (status, headers, _) = call(
            Method::OPTIONS,
            "/v1/me",
            Some("https://admin.maemorkratai.test"),
        );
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
