pub mod account;
pub mod admin;
pub mod auth;
pub mod ip_bans;
pub mod logs;
pub mod monitor;
pub mod status;

use std::ops::RangeInclusive;

use axum::Router;
use axum::extract::FromRequestParts;
use axum::http::HeaderMap;
use axum::http::request::Parts;

use crate::auth::cookie;
use crate::db::accounts::{self, Account};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub fn api_router() -> Router<AppState> {
    Router::new()
        .nest("/auth", auth::router())
        .nest("/account", account::router())
        .nest("/admin", admin::router())
        .nest("/admin/monitor", monitor::router())
        .nest("/admin/ip-bans", ip_bans::router())
        .nest("/admin/logs", logs::router())
        .route("/server/status", axum::routing::get(status::status))
        .route("/health", axum::routing::get(status::health))
}

/// Re-reads the account on every request to check the cookie against the
/// current password hash. Looks up master accounts only, so a game account can
/// never own a session.
async fn current_account(app: &AppState, headers: &HeaderMap) -> ApiResult<Account> {
    let raw = cookie::extract(headers).ok_or(ApiError::Unauthorized)?;

    // The address in the cookie is untrusted until the HMAC verifies.
    let hint = raw.split('|').next().unwrap_or_default();
    if hint.is_empty() {
        return Err(ApiError::Unauthorized);
    }

    let account = accounts::find_master_by_email(&app.db, hint)
        .await?
        .ok_or(ApiError::Unauthorized)?;

    cookie::authenticate(&app.key, &raw, &account.password).ok_or(ApiError::Unauthorized)?;

    // A banned master's sessions end here, on the next request.
    if account.access_level < 0 {
        return Err(ApiError::Unauthorized);
    }

    Ok(account)
}

pub struct SignedIn {
    pub app: AppState,
    pub account: Account,
}

impl FromRequestParts<AppState> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> ApiResult<Self> {
        let account = current_account(app, &parts.headers).await?;
        let app = app.clone();
        Ok(Self { app, account })
    }
}

/// The level is checked per request against the stored value, so a demotion
/// takes effect at once.
///
/// # Errors
///
/// When there is no valid session, or `Forbidden` when its account is no admin.
pub async fn require_admin(app: &AppState, headers: &HeaderMap) -> ApiResult<Account> {
    let account = current_account(app, headers).await?;
    if account.access_level < app.config.admin_access_level {
        return Err(ApiError::Forbidden);
    }
    Ok(account)
}

pub fn audit_admin(event: &str, actor: &Account, mut details: serde_json::Value) {
    details["event"] = event.into();
    details["source"] = "dashboard".into();
    details["admin"] = actor.subject().into();
    commons::audit::record(commons::audit::Category::GmAudit, details);
}

pub const MAX_EMAIL_LENGTH: usize = 254;

/// Client text for a log line: escaped so it cannot forge a line, and cut
/// short.
pub fn log_safe(text: &str) -> String {
    const MAX_CHARS: usize = 80;
    let mut out: String = text
        .chars()
        .take(MAX_CHARS)
        .flat_map(char::escape_debug)
        .collect();
    if text.chars().nth(MAX_CHARS).is_some() {
        out.push('…');
    }
    out
}

/// Behind a Cloudflare Tunnel the peer is always loopback, so
/// `CF-Connecting-IP` is used, and trusted only from a loopback peer: anyone
/// else could invent it.
#[must_use]
pub fn client_ip(headers: &HeaderMap, peer: &std::net::SocketAddr) -> String {
    if peer.ip().is_loopback()
        && let Some(forwarded) = headers
            .get("cf-connecting-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<std::net::IpAddr>().ok())
    {
        return forwarded.to_string();
    }
    peer.ip().to_string()
}

/// # Errors
///
/// `BadRequest` when the login is too short, too long or has other characters.
pub fn validate_login(login: &str, max_length: usize) -> ApiResult<String> {
    let normalized = accounts::normalize_login(login);

    if normalized.len() < 4 {
        return Err(ApiError::BadRequest(
            "username must be at least 4 characters".into(),
        ));
    }
    if normalized.len() > max_length {
        return Err(ApiError::BadRequest(format!(
            "username must be at most {max_length} characters"
        )));
    }
    if !normalized.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError::BadRequest(
            "username may contain only letters and digits".into(),
        ));
    }
    Ok(normalized)
}

/// Returns the password without surrounding blanks, which is what gets hashed:
/// the login server trims too.
///
/// # Errors
///
/// `BadRequest` when the password is too short, too long or not ASCII.
pub fn validate_password(password: &str, length: RangeInclusive<usize>) -> ApiResult<&str> {
    let password = commons::crypt::trim_credential(password);
    if password.len() < *length.start() {
        return Err(ApiError::BadRequest(format!(
            "password must be at least {} characters",
            length.start()
        )));
    }
    if password.len() > *length.end() {
        return Err(ApiError::BadRequest(format!(
            "password must be at most {} characters",
            length.end()
        )));
    }
    if !password.is_ascii() {
        // The game client cannot type a non-ASCII password.
        return Err(ApiError::BadRequest(
            "password must use ASCII characters only".into(),
        ));
    }
    Ok(password)
}

/// # Errors
///
/// `BadRequest` when it does not look like an address.
pub fn validate_email(email: &str) -> ApiResult<String> {
    let email = accounts::normalize_email(email);

    let reject = || ApiError::BadRequest("that doesn't look like an email address".into());

    if email.len() < 3 || email.len() > MAX_EMAIL_LENGTH || email.contains(char::is_whitespace) {
        return Err(reject());
    }

    let (local, domain) = email.split_once('@').ok_or_else(reject)?;

    if local.is_empty() || domain.contains('@') {
        return Err(reject());
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return Err(reject());
    }

    Ok(email)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logged_text_stays_on_one_short_line() {
        assert_eq!(log_safe("bob@example.com"), "bob@example.com");
        assert_eq!(log_safe("a\nWARN b\u{1b}[2J"), "a\\nWARN b\\u{1b}[2J");
        assert_eq!(log_safe(&"a".repeat(5000)), "a".repeat(80) + "…");
    }

    #[test]
    fn credentials_are_normalized_bounded_and_checked() {
        type Check = fn(&str) -> Option<String>;
        let login: Check = |typed| validate_login(typed, 45).ok();
        let password: Check = |typed| validate_password(typed, 8..=45).ok().map(str::to_string);
        let email: Check = |typed| validate_email(typed).ok();
        let long = "a".repeat(46);
        for (field, check, typed, taken_as) in [
            ("login", login, " Alice ", Some("alice")),
            ("login", login, "alice123", Some("alice123")),
            ("login", login, "abc", None),
            ("login", login, long.as_str(), None),
            ("login", login, "alice bob", None),
            ("login", login, "alice!", None),
            ("login", login, "алиса", None),
            ("password", password, "longenough", Some("longenough")),
            (
                "password",
                password,
                "\u{a0}longenough ",
                Some("longenough"),
            ),
            ("password", password, "short", None),
            ("password", password, "short        ", None),
            ("password", password, long.as_str(), None),
            ("password", password, "pässwörd1", None),
            ("email", email, "a@b.c", Some("a@b.c")),
            ("email", email, " A@B.c ", Some("a@b.c")),
            (
                "email",
                email,
                "user@sub.example.com",
                Some("user@sub.example.com"),
            ),
            ("email", email, "nope", None),
            ("email", email, "a@@b", None),
            ("email", email, "@b.c", None),
            ("email", email, "a b@c.d", None),
            ("email", email, "user@localhost", None),
            ("email", email, "user@example.", None),
            ("email", email, "user@.com", None),
        ] {
            assert_eq!(check(typed).as_deref(), taken_as, "{field} {typed:?}");
        }
    }

    #[test]
    fn the_cf_header_is_honored_only_from_loopback() {
        const LOOPBACK: &str = "127.0.0.1:8080";
        const PUBLIC: &str = "198.51.100.2:443";
        for (why, header, peer, ip) in [
            (
                "behind the tunnel",
                Some("203.0.113.7"),
                LOOPBACK,
                "203.0.113.7",
            ),
            ("spoofed", Some("203.0.113.7"), PUBLIC, "198.51.100.2"),
            ("no header", None, LOOPBACK, "127.0.0.1"),
            ("garbage", Some("not-an-ip"), LOOPBACK, "127.0.0.1"),
        ] {
            let mut headers = HeaderMap::new();
            if let Some(header) = header {
                headers.insert("cf-connecting-ip", header.parse().unwrap());
            }
            let peer: std::net::SocketAddr = peer.parse().unwrap();
            assert_eq!(client_ip(&headers, &peer), ip, "{why}");
        }
    }
}
