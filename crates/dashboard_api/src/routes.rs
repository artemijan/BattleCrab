pub mod account;
pub mod admin;
pub mod auth;
pub mod ip_bans;
pub mod logs;
pub mod monitor;
pub mod status;

use axum::Router;
use axum::http::HeaderMap;

use crate::auth::cookie;
use crate::config::DashboardConfig;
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
        .merge(status::router())
}

/// Resolves the session cookie to the master account that owns the session.
///
/// Re-reads the account on every request so the cookie's signature can be
/// checked against the *current* password hash — that check is what makes a
/// password change invalidate outstanding sessions (DASHBOARD.md §5.3).
///
/// The lookup goes through `find_master_by_email`, so a game account can never
/// become the subject of a session even if one is forged into the cookie.
pub async fn current_account(app: &AppState, headers: &HeaderMap) -> ApiResult<Account> {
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

/// `current_account`, plus the admin gate: the session's master account must
/// carry `accessLevel >= AdminAccessLevel`.
///
/// The check runs per request against the *stored* level, so demoting an admin
/// takes effect on their next call — there is no admin flag baked into the
/// cookie to go stale.
pub async fn require_admin(app: &AppState, headers: &HeaderMap) -> ApiResult<Account> {
    let account = current_account(app, headers).await?;
    if account.access_level < app.config.admin_access_level {
        return Err(ApiError::Forbidden);
    }
    Ok(account)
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
pub fn validate_login(login: &str, config: &DashboardConfig) -> ApiResult<String> {
    let normalized = accounts::normalize_login(login);

    if normalized.len() < 4 {
        return Err(ApiError::BadRequest(
            "username must be at least 4 characters".into(),
        ));
    }
    if normalized.len() > config.max_login_length {
        return Err(ApiError::BadRequest(format!(
            "username must be at most {} characters",
            config.max_login_length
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
pub fn validate_password<'a>(password: &'a str, config: &DashboardConfig) -> ApiResult<&'a str> {
    let password = commons::crypt::trim_credential(password);
    if password.len() < config.min_password_length {
        return Err(ApiError::BadRequest(format!(
            "password must be at least {} characters",
            config.min_password_length
        )));
    }
    if password.len() > config.max_password_length {
        return Err(ApiError::BadRequest(format!(
            "password must be at most {} characters",
            config.max_password_length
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

    fn config() -> DashboardConfig {
        DashboardConfig {
            // No status channel in tests: the probe fails fast and
            // `/server/status` reports offline, which is the correct answer
            // when nothing is running.
            status_channel_address: String::new(),
            // No poller in tests; monitor tests attach one explicitly.
            monitor_targets: String::new(),
            metrics_database: String::new(),
            metrics_poll_seconds: 5,
            metrics_retention_days: 7,
            // No log search in tests; its tests attach their own roots.
            log_search_enabled: false,
            log_search_max_bytes: 256 * 1024 * 1024,
            log_search_timeout_ms: 3000,
            log_search_concurrency: 2,
            bind_address: "127.0.0.1".into(),
            port: 0,
            public_base_url: "http://localhost".into(),
            site_base_url: "http://localhost:3000".into(),
            allowed_origins: "battlecrab.com".into(),
            game_data_dir: String::new(),
            database_url: String::new(),
            database_max_connections: 1,
            session_secret: "s".into(),
            session_ttl_days: 7,
            registration_enabled: true,
            min_password_length: 8,
            max_password_length: 45,
            max_login_length: 45,
            max_game_accounts: 5,
            login_rate_limit: 10,
            login_rate_window_secs: 300,
            admin_access_level: 100,
            smtp_host: String::new(),
            email_off: false,
            smtp_port: 587,
            smtp_from: "BattleCrab <no-reply@battlecrab.com>".into(),
            smtp_username: String::new(),
            smtp_password: String::new(),
            // Empty: captcha disabled, like SMTP — tests never touch the network.
            turnstile_secret: String::new(),
            captcha_off: false,
            alert_webhook: String::new(),
        }
    }

    #[test]
    fn login_is_normalized_and_bounded() {
        assert_eq!(validate_login(" Alice ", &config()).unwrap(), "alice");
        assert!(validate_login("abc", &config()).is_err());
        assert!(validate_login(&"a".repeat(46), &config()).is_err());
    }

    #[test]
    fn login_rejects_characters_the_client_cannot_type() {
        assert!(validate_login("alice bob", &config()).is_err());
        assert!(validate_login("alice!", &config()).is_err());
        assert!(validate_login("алиса", &config()).is_err());
        assert!(validate_login("alice123", &config()).is_ok());
    }

    #[test]
    fn password_length_is_enforced_both_ways() {
        assert!(validate_password("short", &config()).is_err());
        assert!(validate_password("longenough", &config()).is_ok());
        assert!(validate_password(&"a".repeat(46), &config()).is_err());
    }

    #[test]
    fn password_is_trimmed_before_it_is_measured() {
        assert_eq!(
            validate_password("\u{a0}longenough ", &config()).unwrap(),
            "longenough"
        );
        assert!(validate_password("short        ", &config()).is_err());
    }

    #[test]
    fn password_must_be_ascii_so_it_is_typeable_in_the_client() {
        assert!(validate_password("pässwörd1", &config()).is_err());
    }

    #[test]
    fn email_shape_is_checked_loosely() {
        assert!(validate_email("a@b.c").is_ok());
        assert_eq!(validate_email(" A@B.c ").unwrap(), "a@b.c");
        assert!(validate_email("nope").is_err());
        assert!(validate_email("a@@b").is_err());
        assert!(validate_email("@b.c").is_err());
        assert!(validate_email("a b@c.d").is_err());
    }

    #[test]
    fn the_cf_header_is_honored_only_from_loopback() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", "203.0.113.7".parse().unwrap());

        let loopback: std::net::SocketAddr = "127.0.0.1:8080".parse().unwrap();
        let public: std::net::SocketAddr = "198.51.100.2:443".parse().unwrap();

        // Behind the tunnel the header is the only truth.
        assert_eq!(client_ip(&headers, &loopback), "203.0.113.7");
        // Directly exposed, a spoofed header must not override the peer.
        assert_eq!(client_ip(&headers, &public), "198.51.100.2");
        // No header at all: the peer stands.
        assert_eq!(client_ip(&HeaderMap::new(), &loopback), "127.0.0.1");
    }

    #[test]
    fn a_garbage_cf_header_falls_back_to_the_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", "not-an-ip".parse().unwrap());
        let loopback: std::net::SocketAddr = "127.0.0.1:8080".parse().unwrap();
        assert_eq!(client_ip(&headers, &loopback), "127.0.0.1");
    }

    #[test]
    fn email_must_have_a_deliverable_domain() {
        // The whole flow hangs on a verification mail arriving, so an address
        // that cannot receive one is rejected up front.
        assert!(validate_email("user@localhost").is_err());
        assert!(validate_email("user@example.").is_err());
        assert!(validate_email("user@.com").is_err());
        assert!(validate_email("user@sub.example.com").is_ok());
    }
}
