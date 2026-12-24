pub mod adapters;
pub mod config;
pub mod error;
pub mod master_data;
pub mod middleware;
pub mod ports;
pub mod reading_event;
pub mod readings;
pub mod routes;
pub mod security;

use crate::adapters::worker_env::WorkerClientAdapter;
use crate::error::ClientError;
use crate::middleware::security::security_pipeline_middleware;
use crate::ports::ClientPorts;
use crate::routes::health::{fallback_method_not_allowed, fallback_not_found, get_health};
use crate::routes::master_data::{get_card_art, get_cards, get_daily_cards, get_reading_config};
use crate::routes::readings::{self as reading_routes, ReadingServices};
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::{Extension, Router};
use tower_service::Service;
use worker::{event, Context, Env, HttpRequest};

pub fn build_router(ports: ClientPorts) -> Router {
    build_router_with_readings(ports, ReadingServices::default())
}

pub fn build_router_with_readings(ports: ClientPorts, services: ReadingServices) -> Router {
    Router::new()
        .route("/health", get(get_health))
        .route("/v1/cards", get(get_cards))
        .route("/v1/daily-cards", get(get_daily_cards))
        .route("/v1/card-art", get(get_card_art))
        .route("/v1/reading-config", get(get_reading_config))
        .route("/v1/reading-options", get(reading_routes::options))
        .route("/v1/readings/intake", post(reading_routes::intake))
        .route("/v1/readings", post(reading_routes::confirm))
        .route(
            "/v1/readings/{id}",
            get(reading_routes::retrieve).delete(reading_routes::remove),
        )
        .route("/v1/readings/{id}/expansion", post(reading_routes::expand))
        .route("/v1/readings/{id}/summary", post(reading_routes::summary))
        // Must come after every `.route(...)`: it is applied to the routes registered so far.
        .method_not_allowed_fallback(fallback_method_not_allowed)
        .fallback(fallback_not_found)
        .layer(Extension(services))
        .layer(from_fn_with_state(
            ports.clone(),
            security_pipeline_middleware,
        ))
        .with_state(ports)
}

#[event(fetch)]
async fn fetch(
    req: HttpRequest,
    env: Env,
    _ctx: Context,
) -> worker::Result<http::Response<axum::body::Body>> {
    let adapter = WorkerClientAdapter::new(env.clone());
    let ports = match adapter.into_ports() {
        Ok(p) => p,
        Err(err) => return Ok(err.into_response_with_request_id("startup")),
    };

    #[cfg(target_arch = "wasm32")]
    let mut router = build_router_with_readings(
        ports.clone(),
        adapters::reading_services::from_env(&env, &ports),
    );
    #[cfg(not(target_arch = "wasm32"))]
    let mut router = build_router(ports);
    let axum_req = req.map(axum::body::Body::new);
    match router.call(axum_req).await {
        Ok(resp) => Ok(resp),
        Err(_) => Ok(ClientError::internal("router dispatch failure")
            .into_response_with_request_id("dispatch")),
    }
}

#[cfg(target_arch = "wasm32")]
#[event(scheduled)]
async fn scheduled(_event: worker::ScheduledEvent, env: Env, context: worker::ScheduleContext) {
    context.wait_until(async move {
        adapters::reading_services::cleanup(&env).await;
    });
}
