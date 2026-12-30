//! The security headers of every response (DASHBOARD.md §9).
//!
//! The website's own, above all its Content-Security-Policy, come from the
//! website's build: `web/dashboard/security-headers.ts` writes them into
//! `dist/_headers`, which Cloudflare applies where it serves the site and
//! [`crate::web::site_headers`] reads here.

use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::state::AppState;

const COMMON: [(&str, &str); 4] = [
    ("x-content-type-options", "nosniff"),
    ("x-frame-options", "DENY"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    ("strict-transport-security", "max-age=31536000"),
];

/// The API answers with JSON: nothing in it may be run, loaded or framed, and
/// no cache keeps what belongs to one account.
const API: [(&str, &str); 2] = [
    (
        "content-security-policy",
        "default-src 'none'; frame-ancestors 'none'",
    ),
    ("cache-control", "no-store"),
];

pub async fn add_security_headers(
    State(app): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let is_api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    let fixed: &[(&'static str, &'static str)] = if is_api { &API } else { &[] };
    for &(name, value) in COMMON.iter().chain(fixed) {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    if !is_api {
        for (name, value) in crate::web::site_headers() {
            headers.insert(name, value);
        }
    }

    // Only for https (RFC 6797 §7.2). `secure_cookies` is the same question.
    if !app.secure_cookies {
        headers.remove(header::STRICT_TRANSPORT_SECURITY);
    }
    response
}
