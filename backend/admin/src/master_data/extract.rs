//! `MasterJson<T>`: the body extractor of every master-data write. Any parse failure
//! (malformed JSON, wrong content type, unknown field, wrong type, missing field) and any
//! `Validate` violation is 400 `VALIDATION_FAILED`, so a handler only sees a valid body.
//! The body cap (413) runs earlier, in the security middleware.

use crate::error::AppError;
use crate::master_data::validate::Validate;
use crate::middleware::security::extract_request_id;
use axum::extract::{FromRequest, Request};
use axum::response::Response;
use axum::Json;
use serde::de::DeserializeOwned;

pub struct MasterJson<T>(pub T);

impl<S, T> FromRequest<S> for MasterJson<T>
where
    T: DeserializeOwned + Validate,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let req_id = extract_request_id(&req);
        let value = match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => value,
            Err(_) => {
                return Err(AppError::validation_failed(
                    "Request body is not valid JSON for this resource.",
                )
                .into_response_with_request_id(&req_id))
            }
        };
        if let Err(violation) = value.validate() {
            return Err(AppError::validation_failed(violation.message())
                .into_response_with_request_id(&req_id));
        }
        Ok(Self(value))
    }
}

/// Keys are immutable: a PUT body's `id`, `card_id` or `key` must equal the path key.
pub fn ensure_path_key(
    path_key: &str,
    body_key: &str,
    field: &'static str,
) -> Result<(), AppError> {
    if path_key == body_key {
        Ok(())
    } else {
        Err(AppError::validation_failed(format!(
            "Field `{field}` must equal the key in the path."
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::validate::text::short_text;
    use crate::master_data::validate::Violation;
    use axum::body::Body;
    use axum::http::{header, StatusCode};
    use axum::routing::post;
    use axum::Router;
    use serde::Deserialize;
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

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Probe {
        name: String,
    }

    impl Validate for Probe {
        fn validate(&self) -> Result<(), Violation> {
            short_text("name", &self.name)
        }
    }

    async fn handler(MasterJson(probe): MasterJson<Probe>) -> String {
        probe.name
    }

    fn send(content_type: Option<&str>, body: &str) -> (StatusCode, serde_json::Value, String) {
        block_on(async {
            let mut req = axum::http::Request::post("/probe");
            if let Some(content_type) = content_type {
                req = req.header(header::CONTENT_TYPE, content_type);
            }
            let res = Router::new()
                .route("/probe", post(handler))
                .oneshot(req.body(Body::from(body.to_string())).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let bytes = axum::body::to_bytes(res.into_body(), 1 << 16)
                .await
                .unwrap();
            let text = String::from_utf8(bytes.to_vec()).unwrap();
            let json = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);
            (status, json, text)
        })
    }

    #[test]
    fn valid_body_reaches_the_handler() {
        let (status, _, text) = send(Some("application/json"), r#"{"name":"The Fool"}"#);
        assert_eq!(status, StatusCode::OK);
        assert_eq!(text, "The Fool");
    }

    #[test]
    fn every_parse_failure_is_validation_failed() {
        let cases = [
            (Some("application/json"), "{not json"),
            (Some("application/json"), r#"{"name":"a","extra":1}"#),
            (Some("application/json"), r#"{"name":5}"#),
            (Some("application/json"), "{}"),
            (Some("text/plain"), r#"{"name":"a"}"#),
            (None, r#"{"name":"a"}"#),
        ];
        for (content_type, body) in cases {
            let (status, json, _) = send(content_type, body);
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(json["code"], "VALIDATION_FAILED", "{body}");
        }
    }

    #[test]
    fn validation_message_names_field_and_rule_but_not_the_value() {
        let (status, json, _) = send(Some("application/json"), "{\"name\":\"bad\\u0007value\"}");
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "VALIDATION_FAILED");
        let message = json["message"].as_str().unwrap();
        assert!(message.contains("name") && message.contains("control_character"));
        assert!(!message.contains("bad") && !message.contains("value\u{7}"));
    }

    #[test]
    fn path_key_must_equal_body_key() {
        assert!(ensure_path_key("work", "work", "key").is_ok());
        let err = ensure_path_key("work", "career", "key").unwrap_err();
        assert_eq!(err.status, StatusCode::BAD_REQUEST);
        assert_eq!(err.code, "VALIDATION_FAILED");
        assert!(!err.public_message.contains("career"));
    }
}
