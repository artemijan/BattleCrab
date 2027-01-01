pub mod alerts;
pub mod auth;
pub mod config;
pub mod cors;
pub mod csrf;
pub mod db;
pub mod error;
pub mod headers;
mod http_client;
pub mod items;
pub mod logsearch;
pub mod mail;
pub mod monitor;
pub mod routes;
pub mod state;
pub mod turnstile;
pub mod web;

use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, header};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::state::AppState;

/// Credentialed CORS: the allowed origin comes only from `cors::OriginPolicy`
/// (never `*` or an echo), `X-Requested-With` must be allowed (the CSRF gate
/// needs it) and so must every method the SPA uses. The cookie stays
/// `SameSite=Lax` since both hosts are same-site.
fn cors_layer(state: &AppState) -> CorsLayer {
    let policy = state.origin_policy.clone();

    if policy.is_empty() {
        tracing::warn!(
            "AllowedOrigins is empty — no browser origin may call this API. \
             Set it to the site's domain, e.g. battlecrab.com"
        );
    } else {
        tracing::info!("CORS origin rules: {:?}", policy.rules());
    }

    let allow_origin = AllowOrigin::predicate(move |origin: &HeaderValue, _parts: &Parts| {
        origin.to_str().is_ok_and(|origin| policy.allows(origin))
    });

    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::HeaderName::from_static("x-requested-with"),
        ])
        .max_age(Duration::from_secs(600))
}

const MAX_BODY_BYTES: usize = 16 * 1024;

pub fn app(state: AppState) -> Router {
    // CORS is outermost so that error responses carry the headers too.
    let api = routes::api_router()
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        // OPTIONS is exempt inside, so preflights pass through.
        .layer(axum::middleware::from_fn(csrf::require_custom_header))
        .layer(cors_layer(&state));

    Router::new()
        .nest("/api/v1", api)
        .fallback(web::serve_spa)
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        // Outermost: refusals and preflights carry the headers too.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            headers::add_security_headers,
        ))
        .with_state(state)
}
