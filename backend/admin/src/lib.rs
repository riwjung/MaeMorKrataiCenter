pub mod adapters;
pub mod auth;
pub mod config;
pub mod error;
pub mod knowledge;
pub mod master_data;
pub mod middleware;
pub mod ports;
pub mod routes;

use crate::adapters::worker_env::WorkerEnvAdapter;
use crate::error::AppError;
use crate::knowledge::upload_routes;
use crate::middleware::security::request_id_and_headers_middleware;
use crate::ports::AppPorts;
use crate::routes::auth::{get_me, post_login, post_logout, post_refresh, post_rotate_keys};
use crate::routes::health::{fallback_method_not_allowed, fallback_not_found, get_health};
use crate::routes::jwks::get_jwks;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::Router;
use tower_service::Service;
use worker::{event, Context, Env, HttpRequest};

// The Worker constructs its router for each request. A single large upload can
// issue over a thousand requests, all under the same route prefix.
fn router_for_path(path: &str, ports: AppPorts) -> Router {
    if path
        .strip_prefix(upload_routes::UPLOADS)
        .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/'))
    {
        return with_middleware(upload_routes::routes(), ports);
    }
    build_router(ports)
}

pub fn build_router(ports: AppPorts) -> Router {
    let routes = Router::new()
        .route("/health", get(get_health))
        .route("/.well-known/jwks.json", get(get_jwks))
        .route("/v1/auth/login", post(post_login))
        .route("/v1/auth/refresh", post(post_refresh))
        .route("/v1/auth/logout", post(post_logout))
        .route("/v1/me", get(get_me))
        .route("/v1/admin/auth/keys/rotate", post(post_rotate_keys))
        .merge(crate::master_data::routes::routes())
        .merge(crate::knowledge::release_routes::routes())
        .merge(crate::knowledge::reading_routes::routes())
        .merge(upload_routes::routes());
    with_middleware(routes, ports)
}

fn with_middleware(routes: Router<AppPorts>, ports: AppPorts) -> Router {
    routes
        // Must come after every `.route(...)` and `.merge(...)`: it covers the routes registered so far.
        .method_not_allowed_fallback(fallback_method_not_allowed)
        .fallback(fallback_not_found)
        .layer(from_fn_with_state(
            ports.clone(),
            request_id_and_headers_middleware,
        ))
        .with_state(ports)
}

#[event(fetch)]
async fn fetch(
    req: HttpRequest,
    env: Env,
    _ctx: Context,
) -> worker::Result<http::Response<axum::body::Body>> {
    let adapter = WorkerEnvAdapter::new(env);
    let ports = match adapter.into_ports() {
        Ok(p) => p,
        Err(err) => return Ok(err.into_response_with_request_id("startup")),
    };

    let mut router = router_for_path(req.uri().path(), ports);
    let axum_req = req.map(axum::body::Body::new);
    match router.call(axum_req).await {
        Ok(resp) => Ok(resp),
        Err(_) => {
            Ok(AppError::internal("router dispatch failure")
                .into_response_with_request_id("dispatch"))
        }
    }
}
