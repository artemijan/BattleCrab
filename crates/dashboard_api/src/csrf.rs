//! `SameSite=Lax` lets some cross-site form posts through, so mutating requests
//! need a custom header, which forces a CORS preflight. GET and HEAD are
//! exempt, so they must never mutate state.

use axum::extract::Request;
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub const REQUIRED_HEADER: &str = "x-requested-with";

pub async fn require_custom_header(request: Request, next: Next) -> Response {
    let is_safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );

    if !is_safe && !request.headers().contains_key(REQUIRED_HEADER) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({
                "error": { "code": "csrf", "message": "missing X-Requested-With header" }
            })),
        )
            .into_response();
    }

    next.run(request).await
}
