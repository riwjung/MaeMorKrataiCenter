use crate::config::AppConfig;
use crate::error::AppError;
use crate::ports::AppPorts;
use axum::body::Body;
use axum::extract::{FromRequest, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::Json;
use backend_knowledge_store::upload_parts::TRANSFER_PART_MAX_BYTES;
use serde::de::DeserializeOwned;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RequestId(pub String);

pub fn extract_request_id(req: &Request) -> String {
    req.extensions()
        .get::<RequestId>()
        .map(|r| r.0.clone())
        .unwrap_or_else(|| "unassigned".to_string())
}

pub fn client_ip_key(req: &Request, scope: &str) -> String {
    let ip = req
        .headers()
        .get("cf-connecting-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .unwrap_or("unknown");
    format!("{scope}:{ip}")
}

pub async fn request_id_and_headers_middleware(
    State(ports): State<AppPorts>,
    mut req: Request,
    next: Next,
) -> Response {
    let req_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic()))
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    req.extensions_mut().insert(RequestId(req_id.clone()));

    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .map(ToString::to_string);
    let method = req.method().clone();
    let origin_allowed = origin
        .as_deref()
        .map(|o| ports.config.is_origin_allowed(o))
        .unwrap_or(false);

    if method == Method::OPTIONS {
        if let Some(ref orig) = origin {
            if origin_allowed {
                let mut res = Response::new(Body::empty());
                *res.status_mut() = StatusCode::NO_CONTENT;
                apply_cors_headers(&mut res, orig);
                apply_security_headers(&mut res, &req_id, false);
                return res;
            }
        }
        let mut res =
            AppError::forbidden("Origin not allowed.").into_response_with_request_id(&req_id);
        apply_security_headers(&mut res, &req_id, true);
        return res;
    }

    if let Some(ref _orig) = origin {
        if !origin_allowed && is_state_changing(&method) {
            let mut res = AppError::forbidden("Cross-origin request rejected.")
                .into_response_with_request_id(&req_id);
            apply_security_headers(&mut res, &req_id, true);
            return res;
        }
    }

    // Enforce the route-specific Content-Length and body byte caps before handlers run.
    let max_bytes = body_cap(&ports.config, &method, req.uri().path());
    if let Some(cl_val) = req.headers().get(header::CONTENT_LENGTH) {
        if let Ok(cl_str) = cl_val.to_str() {
            if let Ok(len) = cl_str.trim().parse::<usize>() {
                if len > max_bytes {
                    let mut res =
                        AppError::payload_too_large().into_response_with_request_id(&req_id);
                    if origin_allowed {
                        if let Some(ref orig) = origin {
                            apply_cors_headers(&mut res, orig);
                        }
                    }
                    apply_security_headers(&mut res, &req_id, true);
                    return res;
                }
            }
        }
    }

    let (parts, body) = req.into_parts();
    let buffered = match axum::body::to_bytes(body, max_bytes).await {
        Ok(b) => b,
        Err(_) => {
            let mut res = AppError::payload_too_large().into_response_with_request_id(&req_id);
            if origin_allowed {
                if let Some(ref orig) = origin {
                    apply_cors_headers(&mut res, orig);
                }
            }
            apply_security_headers(&mut res, &req_id, true);
            return res;
        }
    };
    let rebuilt = Request::from_parts(parts, Body::from(buffered));

    let mut res = next.run(rebuilt).await;
    if origin_allowed {
        if let Some(ref orig) = origin {
            apply_cors_headers(&mut res, orig);
        }
    }
    let preserve_cache = res.headers().contains_key(header::CACHE_CONTROL);
    apply_security_headers(&mut res, &req_id, !preserve_cache);
    res
}

const RELEASE_UPLOAD_PREFIX: &str = "/v1/admin/knowledge/releases/";

/// The whole-file PUT and resumable part PUT have their own byte limits (D54 and D60).
pub fn body_cap(config: &AppConfig, method: &Method, path: &str) -> usize {
    if *method == Method::PUT {
        if path
            .strip_prefix(RELEASE_UPLOAD_PREFIX)
            .is_some_and(|id| !id.is_empty() && !id.contains('/'))
        {
            return config.max_upload_bytes;
        }
        if let Some((job, index)) = path
            .strip_prefix(crate::knowledge::upload_routes::UPLOADS)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.split_once("/parts/"))
        {
            if !job.is_empty() && !job.contains('/') && !index.is_empty() && !index.contains('/') {
                return config.max_body_bytes.min(TRANSFER_PART_MAX_BYTES);
            }
        }
    }
    config.max_body_bytes
}

fn is_state_changing(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn apply_cors_headers(res: &mut Response, allowed_origin: &str) {
    let headers = res.headers_mut();
    if let Ok(val) = HeaderValue::from_str(allowed_origin) {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
    }
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_CREDENTIALS,
        HeaderValue::from_static("true"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, Content-Type, X-CSRF-Protection"),
    );
    headers.insert(header::VARY, HeaderValue::from_static("Origin"));
}

fn apply_security_headers(res: &mut Response, request_id: &str, force_no_store: bool) {
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    if force_no_store {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if let Ok(val) = HeaderValue::from_str(request_id) {
        headers.insert("x-request-id", val);
    }
}

pub struct ValidatedJson<T>(pub T);

impl<S, T> FromRequest<S> for ValidatedJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let req_id = extract_request_id(&req);
        match Json::<T>::from_request(req, state).await {
            Ok(Json(val)) => Ok(Self(val)),
            Err(_) => Err(AppError::bad_request("Malformed JSON payload.")
                .into_response_with_request_id(&req_id)),
        }
    }
}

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
    fn resumable_part_put_has_an_eight_kibibyte_cap() {
        assert_eq!(
            body_cap(
                &config(),
                &Method::PUT,
                "/v1/admin/knowledge/uploads/job/parts/0"
            ),
            8192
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
            (Method::POST, "/v1/admin/knowledge/uploads"),
            (Method::PUT, "/v1/admin/knowledge/uploads/job/parts"),
            (Method::PUT, "/v1/admin/knowledge/uploads/job/parts/0/extra"),
            (Method::PUT, "/v1/admin/knowledge/uploadsX/job/parts/0"),
            (Method::POST, "/v1/admin/knowledge/uploads/job/parts/0"),
        ];
        for (method, path) in cases {
            assert_eq!(body_cap(&cfg, &method, path), 65_536, "{method} {path}");
        }
    }
}
