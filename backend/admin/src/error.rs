use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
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

#[derive(Debug, Clone)]
pub struct AppError {
    pub status: StatusCode,
    pub code: &'static str,
    pub public_message: String,
    pub internal_detail: Option<String>,
    pub clear_refresh_cookie: Option<String>,
    /// Serialized as the envelope's `details`. Only client errors set it. Boxed so
    /// `AppError` stays under clippy's `result_large_err` limit (128 bytes).
    pub details: Option<Box<Value>>,
}

impl AppError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "BAD_REQUEST",
            public_message: message.into(),
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "UNAUTHORIZED",
            public_message: message.into(),
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn unauthorized_and_clear_cookie(
        message: impl Into<String>,
        set_cookie_header: String,
    ) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "UNAUTHORIZED",
            public_message: message.into(),
            internal_detail: None,
            clear_refresh_cookie: Some(set_cookie_header),
            details: None,
        }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "FORBIDDEN",
            public_message: message.into(),
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
        }
    }

    fn client_error(status: StatusCode, code: &'static str, message: String) -> Self {
        Self {
            status,
            code,
            public_message: message,
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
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
    pub fn method_not_allowed() -> Self {
        Self::client_error(
            StatusCode::METHOD_NOT_ALLOWED,
            "METHOD_NOT_ALLOWED",
            "Method not allowed for this resource.".to_string(),
        )
    }

    pub fn payload_too_large() -> Self {
        Self {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            code: "PAYLOAD_TOO_LARGE",
            public_message: "Request body exceeds maximum allowed size.".to_string(),
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn rate_limited() -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "RATE_LIMITED",
            public_message: "Too many requests. Try again later.".to_string(),
            internal_detail: None,
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn service_unavailable(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "SERVICE_UNAVAILABLE",
            public_message: "Required service dependency is unavailable.".to_string(),
            internal_detail: Some(detail.into()),
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn internal(detail: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL_ERROR",
            public_message: "An unexpected internal error occurred.".to_string(),
            internal_detail: Some(detail.into()),
            clear_refresh_cookie: None,
            details: None,
        }
    }

    pub fn into_response_with_request_id(self, request_id: &str) -> Response {
        if self.status.is_server_error() {
            if let Some(detail) = &self.internal_detail {
                log_server_error(request_id, self.code, detail);
            }
        }
        let mut response = (
            self.status,
            Json(ErrorEnvelope {
                request_id: request_id.to_string(),
                code: self.code.to_string(),
                message: self.public_message,
                details: self.details.map(|d| *d),
            }),
        )
            .into_response();

        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        if let Ok(val) = HeaderValue::from_str(request_id) {
            headers.insert("x-request-id", val);
        }
        if let Some(cookie) = self.clear_refresh_cookie {
            if let Ok(val) = HeaderValue::from_str(&cookie) {
                headers.append(header::SET_COOKIE, val);
            }
        }
        response
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        self.into_response_with_request_id("unassigned")
    }
}

/// Server-side log for 5xx errors. The detail stays out of the response body;
/// it only goes to the Worker log (`wrangler tail` / dashboard) with the request id.
#[cfg(target_arch = "wasm32")]
fn log_server_error(request_id: &str, code: &str, detail: &str) {
    worker::console_error!("request_id={request_id} code={code} detail={detail}");
}

#[cfg(not(target_arch = "wasm32"))]
fn log_server_error(_request_id: &str, _code: &str, _detail: &str) {}

/// Row-parse failures of the shared master-data crate: a missing `daily_meta` row is 503
/// (the seed has not run), any other parse problem is 500.
impl From<backend_master_data::parse::RowsError> for AppError {
    fn from(err: backend_master_data::parse::RowsError) -> Self {
        match &err {
            backend_master_data::parse::RowsError::MissingDailyMeta => {
                Self::service_unavailable(err.to_string())
            }
            backend_master_data::parse::RowsError::Decode(_)
            | backend_master_data::parse::RowsError::SetCount { .. } => {
                Self::internal(err.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_error_never_exposes_internal_detail() {
        let err = AppError::internal("SQLITE_CONSTRAINT: users.email leaked detail");
        assert_eq!(err.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!err.public_message.contains("SQLITE"));
    }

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

    fn body_json(response: Response) -> serde_json::Value {
        let bytes =
            super::tests_support::block_on(axum::body::to_bytes(response.into_body(), 1 << 16))
                .unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[test]
    fn envelope_omits_details_when_none() {
        let json = body_json(
            AppError::not_found("Release not found.").into_response_with_request_id("r1"),
        );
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
        let readiness =
            serde_json::json!({"readiness":{"complete":1,"missing":0,"unconfirmed":1,"issues":[]}});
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
}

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
