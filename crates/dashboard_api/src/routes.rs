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

/// Resolves the session cookie to the master account that owns the session.
///
/// Re-reads the account on every request so the cookie's signature can be
/// checked against the *current* password hash — that check is what makes a
/// password change invalidate outstanding sessions (DASHBOARD.md §5.3).
///
/// The lookup goes through `find_master_by_email`, so a game account can never
/// become the subject of a session even if one is forged into the cookie.
async fn current_account(app: &AppState, headers: &HeaderMap) -> ApiResult<Account> {
    let raw = cookie::extract(headers).ok_or(ApiError::Unauthorized)?;

    // The address inside the cookie is untrusted until the HMAC verifies; it is
    // used only to find which account's hash to verify against.
    let hint = raw.split('|').next().unwrap_or_default();
    if hint.is_empty() {
        return Err(ApiError::Unauthorized);
    }

    let account = accounts::find_master_by_email(&app.db, hint)
        .await?
        .ok_or(ApiError::Unauthorized)?;

    cookie::authenticate(&app.key, &raw, &account.password).ok_or(ApiError::Unauthorized)?;

    // A banned master's sessions die here, on the next request — which is the
    // instant revocation the signed-cookie design otherwise lacks, and it works
    // exactly because the account is re-read every time.
    if account.access_level < 0 {
        return Err(ApiError::Unauthorized);
    }

    Ok(account)
}

/// The signed-in master account a request comes from; without a valid session
/// the request is refused as unauthorized before its body is read.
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

/// `current_account`, plus the admin gate: the session's master account must
/// carry `accessLevel >= AdminAccessLevel`.
///
/// The check runs per request against the *stored* level, so demoting an admin
/// takes effect on their next call — there is no admin flag baked into the
/// cookie to go stale.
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

/// The GM audit record (DASHBOARD.md §16.5) of what an admin did here:
/// `details`, with who and what kind of event it was.
pub fn audit_admin(event: &str, actor: &Account, mut details: serde_json::Value) {
    details["event"] = event.into();
    details["source"] = "dashboard".into();
    details["admin"] = actor.subject().into();
    commons::audit::record(commons::audit::Category::GmAudit, details);
}

/// The longest address mail can be sent to (RFC 5321), and so the longest one
/// an account can have.
pub const MAX_EMAIL_LENGTH: usize = 254;

/// Text from a client as it may go into a log line: escaped, so that it cannot
/// start a line of its own, and cut short.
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

/// The real client address, for rate-limit keys and Turnstile's `remoteip`.
///
/// Production runs behind a Cloudflare Tunnel: `cloudflared` dials out and
/// forwards to a loopback bind, so the TCP peer is always `127.0.0.1` and
/// keying anything on it collapses every visitor into one bucket. Cloudflare
/// sets `CF-Connecting-IP` on every request it proxies.
///
/// The header is trusted **only when the peer is loopback** — that is what
/// makes it safe: on the tunnel deployment nothing but `cloudflared` can reach
/// the socket, while a directly exposed instance keeps using the TCP peer and
/// ignores whatever headers a client invents.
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

/// Account names must survive the round trip into the game client's login box.
/// Restricting to ASCII alphanumerics keeps us inside what the client accepts.
///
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

/// Length is the meaningful lever here: the salted hash (DASHBOARD.md §5.2)
/// makes each guess at a leaked table slow, but a short password needs few.
///
/// Returns the password without the blanks around it, which is what gets
/// hashed: the login server trims what the client sends.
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
        // The client's login box is not UTF-8 friendly; a non-ASCII password
        // would hash fine here and then be untypeable in the game.
        return Err(ApiError::BadRequest(
            "password must use ASCII characters only".into(),
        ));
    }
    Ok(password)
}

/// Shape check only — real validation is still "the verification mail arrived".
/// It is deliberately not an RFC 5322 parser; the goal is to reject typos and
/// non-addresses (the address is now the account identity), not to litigate
/// exotic-but-legal forms.
///
/// Returns the normalized (trimmed, lowercased) address, which is what gets
/// stored and compared.
///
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

    // A second '@' lands in `domain`; catching it here also rejects "a@@b".
    if local.is_empty() || domain.contains('@') {
        return Err(reject());
    }
    // Require a dotted domain with non-empty labels: "user@localhost" and
    // "user@example." cannot receive the verification mail this flow depends on.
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

    /// A login must be typeable in the client. A password is trimmed before it
    /// is measured, and ASCII for the same reason. The whole flow hangs on a
    /// verification mail arriving, so an address that cannot receive one is
    /// rejected up front; its shape is checked loosely.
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
