//! Registration, login, logout, email verification, and the stateless
//! password-reset flow.
//!
//! Everything here operates on **master accounts** (`accounts.login IS NULL`),
//! whose identity is their email address — see the `db::accounts` module docs.
//! Game accounts have login names but are never a dashboard session subject.

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

use crate::auth::{cookie, hash_password, token, verify_password};
use crate::db::accounts;
use crate::error::{ApiError, ApiResult};
use crate::mail::LinkMail;
use crate::routes::{
    MAX_EMAIL_LENGTH, client_ip, current_account, log_safe, validate_email, validate_password,
};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", axum::routing::post(register))
        .route("/login", axum::routing::post(login))
        .route("/logout", axum::routing::post(logout))
        .route("/me", axum::routing::get(me))
        .route(
            "/resend-verification",
            axum::routing::post(resend_verification),
        )
        .route("/forgot-password", axum::routing::post(forgot_password))
        .route("/reset-password", axum::routing::post(reset_password))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    pub email: String,
    pub password: String,
    /// Turnstile token from the SPA's widget. Register requires it whenever
    /// the verifier is enabled; login only demands one once the rate limiter
    /// starts rejecting.
    #[serde(default)]
    pub captcha_token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub email: Option<String>,
    pub is_verified: bool,
    /// Whether the `/admin` API and the SPA's admin routes are open to this
    /// session. A boolean rather than the raw level: the number is a server
    /// detail, and the SPA only ever branches on yes/no.
    pub is_admin: bool,
}

impl AccountView {
    /// Needs the config because "is an admin" is a comparison against
    /// `AdminAccessLevel`, not a fact stored on the row.
    pub fn new(account: &accounts::Account, config: &crate::config::DashboardConfig) -> Self {
        AccountView {
            email: account.email.clone(),
            is_verified: account.is_verified(),
            is_admin: account.access_level >= config.admin_access_level,
        }
    }
}

/// Builds the `Set-Cookie` header for a session on the given subject.
fn session_headers(app: &AppState, subject: &str, password_hash: &str) -> ApiResult<HeaderMap> {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&cookie::issue(
            &app.key,
            subject,
            password_hash,
            app.config.session_ttl_days,
            app.secure_cookies,
        ))
        .map_err(|_| ApiError::BadRequest("invalid session".into()))?,
    );
    Ok(headers)
}

/// Sends the "confirm your address" mail. A delivery failure is logged, never
/// surfaced: registration itself succeeded, and failing the request would tell
/// the user their account does not exist when it does. `/resend-verification`
/// is the retry path.
async fn send_verification(app: &AppState, email: &str) {
    let raw = token::issue_verify_email(&app.key, email);
    // site_base_url: /verify-email is an SPA route, not an API one.
    let link = format!("{}/verify-email?token={raw}", app.config.site_base_url);

    if let Err(e) = app
        .mailer
        .send(LinkMail::ConfirmEmail, email, email, &link)
        .await
    {
        tracing::error!(
            "failed to send verification email for {}: {e}",
            log_safe(email)
        );
    }
}

async fn register(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> ApiResult<impl IntoResponse> {
    if !app.config.registration_enabled {
        return Err(ApiError::RegistrationDisabled);
    }

    let ip = client_ip(&headers, &peer);
    // Captcha before the limiter, so a fumbled widget doesn't burn the tight
    // 5/hour budget. Not a bypass: tokens are single-use at siteverify, so
    // captcha-passing traffic still lands on the limiter below.
    app.turnstile
        .verify(body.captcha_token.as_deref(), Some(&ip))
        .await?;

    if !app.register_limiter.check(&ip) {
        return Err(ApiError::RateLimited);
    }

    let email = validate_email(&body.email)?;
    let password = validate_password(&body.password, app.config.password_length())?;

    // The game's scheme — see DASHBOARD.md §3.1. The master account never
    // logs into the game, but the game accounts created under it reuse this
    // hashing, so there is one implementation for both.
    let hash = hash_password(password).await;
    let account = accounts::create_master(&app.db, &email, &hash).await?;
    tracing::info!("registered master account {}", log_safe(&email));
    commons::audit::record(
        commons::audit::Category::Accounting,
        serde_json::json!({
            "event": "master_account_registered",
            "source": "dashboard",
            "email": email,
        }),
    );

    send_verification(&app, &email).await;

    let headers = session_headers(&app, account.subject(), &hash)?;
    let view = AccountView::new(&account, &app.config);
    Ok((StatusCode::CREATED, headers, Json(view)))
}

async fn login(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> ApiResult<impl IntoResponse> {
    // Not `validate_email`: a stricter validator would turn a login attempt for
    // an address that predates the current rules into a 400 instead of a clean
    // "invalid credentials". Normalize only — but an address no account can have
    // gets that answer here, before it becomes a limiter key or a log line.
    let email = accounts::normalize_email(&body.email);
    if email.len() > MAX_EMAIL_LENGTH {
        return Err(ApiError::InvalidCredentials);
    }

    // Limit per-IP *and* per-account: neither a spray from many IPs at one
    // account nor a walk of many accounts from one IP should get a free pass.
    // The account's budget is charged even when the address is over its own:
    // short-circuiting would leave it silently untouched. Only a new account
    // key is not added then, or one address could fill the limiter's table with
    // names. Nothing is lost by it: such an attempt is refused below, or costs a
    // captcha.
    let ip = client_ip(&headers, &peer);
    let ip_key = format!("ip:{ip}");
    let account_key = format!("account:{email}");
    let pair_key = format!("{ip} {email}");
    let ip_ok = app.login_limiter.check(&ip_key);
    let (account_ok, pair_ok) = if ip_ok {
        (
            app.login_limiter.check(&account_key),
            app.login_pair_limiter.check(&pair_key),
        )
    } else {
        (
            app.login_limiter.check_known(&account_key),
            app.login_pair_limiter.check_known(&pair_key),
        )
    };
    // Anyone can spend an account's budget, so that alone must not refuse its
    // owner. With a verifier it costs a captcha; without one, each address is
    // left with a few tries of its own on that account.
    let captcha = app.turnstile.is_enabled();
    if !ip_ok || (!account_ok && (captcha || !pair_ok)) {
        // With no verifier configured the limiter stays a hard stop — it is
        // the primary defence against guessing, and a missing env var must not
        // turn into a bypass.
        if !captcha {
            tracing::warn!("rate limited login for {} from {ip}", log_safe(&email));
            return Err(ApiError::RateLimited);
        }
        // A valid single-use token buys exactly this attempt past the limiter:
        // each further try costs the caller another solved challenge. Missing
        // token → `captcha_required`, which is the SPA's cue to show the widget.
        tracing::warn!(
            "rate limited login for {} from {ip} — demanding a captcha",
            log_safe(&email)
        );
        app.turnstile
            .verify(body.captcha_token.as_deref(), Some(&ip))
            .await?;
    }

    // Master lookup only: a game account shares this address, and matching one
    // here would let a sub-account password open the owner's dashboard.
    let account = accounts::find_master_by_email(&app.db, &email).await?;

    // Verify even when the account is missing, against a dummy hash, so the
    // response time doesn't reveal which addresses exist.
    let stored = account
        .as_ref()
        .map(|a| a.password.clone())
        .unwrap_or_default();
    let ok = verify_password(&body.password, &stored).await;

    let Some(account) = account.filter(|_| ok) else {
        return Err(ApiError::InvalidCredentials);
    };

    // Only after the password verified — a banned answer for a wrong password
    // would leak which addresses exist. `current_account` re-checks on every
    // later request, so a ban also kills sessions that are already open.
    if account.access_level < 0 {
        return Err(ApiError::AccountBanned);
    }

    // A legitimate user who fumbled a few attempts shouldn't stay throttled.
    // Only this address's attempts on this account are given back: a login of
    // one's own must not buy more guesses at other accounts.
    let spent = app.login_pair_limiter.take(&pair_key);
    app.login_limiter.refund(&ip_key, spent);
    app.login_limiter.refund(&account_key, spent);

    let hash = upgraded_hash(&app, &account, &body.password).await?;

    // An unverified address can still sign in — it just carries `isVerified:
    // false` so the SPA can nag. Locking the account out would strand anyone
    // whose verification mail bounced, with no way to ask for another.
    let headers = session_headers(&app, account.subject(), &hash)?;
    let view = AccountView::new(&account, &app.config);
    Ok((headers, Json(view)))
}

/// The stored hash of an account whose `password` was just verified, for its
/// session. A hash of the old kind is replaced by a salted one first, which
/// ends the account's other sessions this once: they sign over the hash.
async fn upgraded_hash(
    app: &AppState,
    account: &accounts::Account,
    password: &str,
) -> ApiResult<String> {
    if !commons::crypt::password_needs_upgrade(&account.password) {
        return Ok(account.password.clone());
    }
    let hash = hash_password(password).await;
    let subject = account.subject();
    match accounts::replace_master_password(&app.db, subject, &account.password, &hash).await {
        Ok(true) => return Ok(hash),
        Ok(false) => {}
        // The next login tries again.
        Err(e) => {
            tracing::warn!("no salted hash for {}: {e}", log_safe(subject));
            return Ok(account.password.clone());
        }
    }
    // Stored anew since it was read: by another login's upgrade, or because the
    // password was changed, and then this one is no longer good.
    let current = accounts::find_master_by_email(&app.db, subject)
        .await?
        .ok_or(ApiError::InvalidCredentials)?;
    if !verify_password(password, &current.password).await {
        return Err(ApiError::InvalidCredentials);
    }
    Ok(current.password)
}

async fn logout(State(app): State<AppState>) -> ApiResult<impl IntoResponse> {
    // Clears this browser's cookie. There is no server-side session to delete,
    // so "log out everywhere" is a password change (DASHBOARD.md §5.3).
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&cookie::clear(app.secure_cookies))
            .map_err(|_| ApiError::BadRequest("invalid session".into()))?,
    );
    Ok((headers, StatusCode::NO_CONTENT))
}

async fn me(State(app): State<AppState>, headers: HeaderMap) -> ApiResult<Json<AccountView>> {
    let account = current_account(&app, &headers).await?;
    Ok(Json(AccountView::new(&account, &app.config)))
}

/// Re-sends the confirmation mail for the signed-in account.
///
/// Limited per address and per account: anyone can register somebody else's
/// address, and each request puts another mail in that inbox.
async fn resend_verification(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let account = current_account(&app, &headers).await?;

    if account.is_verified() {
        // Nothing to confirm. Reporting success would be a lie the UI acts on.
        return Err(ApiError::BadRequest(
            "this address is already confirmed".into(),
        ));
    }

    let Some(email) = account.email.as_deref() else {
        return Err(ApiError::BadRequest("no email address on file".into()));
    };
    if !app.resend_ip_limiter.check(&client_ip(&headers, &peer))
        || !app.resend_account_limiter.check(email)
    {
        return Err(ApiError::RateLimited);
    }
    send_verification(&app, email).await;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgotPasswordRequest {
    pub email: String,
    #[serde(default)]
    pub captcha_token: Option<String>,
}

async fn forgot_password(
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<ForgotPasswordRequest>,
) -> ApiResult<StatusCode> {
    // Captcha and a per-IP budget, both before the lookup: each request can
    // send a mail, so an uncapped endpoint lets one host bomb an inbox and
    // burn the SES sender reputation. Neither gate depends on whether the
    // address exists, so neither is an enumeration oracle.
    let ip = client_ip(&headers, &peer);
    app.turnstile
        .verify(body.captcha_token.as_deref(), Some(&ip))
        .await?;
    if !app.forgot_limiter.check(&ip) {
        return Err(ApiError::RateLimited);
    }

    // Always 202, whether or not the address exists — otherwise this endpoint
    // becomes an account-enumeration oracle.
    if let Some(account) = accounts::find_master_by_email(&app.db, &body.email).await? {
        let subject = account.subject().to_string();
        let raw = token::issue_reset(&app.key, &subject, &account.password);
        // site_base_url, not public_base_url: /reset-password is a route in the
        // SPA, which no longer lives on the API's origin.
        let link = format!("{}/reset-password?token={raw}", app.config.site_base_url);

        // A delivery failure must NOT change the response: whether the address
        // exists, and whether SES accepted the message, are both invisible to
        // the caller by design. Log it and move on.
        if let Err(e) = app
            .mailer
            .send(LinkMail::ResetPassword, &subject, &subject, &link)
            .await
        {
            tracing::error!("failed to send reset email for {}: {e}", log_safe(&subject));
        }
    }
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
pub struct ResetPasswordRequest {
    pub token: String,
    pub password: String,
}

async fn reset_password(
    State(app): State<AppState>,
    Json(body): Json<ResetPasswordRequest>,
) -> ApiResult<StatusCode> {
    let password = validate_password(&body.password, app.config.password_length())?;

    // The token carries the address in cleartext, but is only trusted after the
    // HMAC verifies against that account's *current* hash — which is what makes
    // it single-use (DASHBOARD.md §5.4).
    let claimed = decode_subject_hint(&body.token).ok_or(ApiError::InvalidToken)?;
    let account = accounts::find_master_by_email(&app.db, &claimed)
        .await?
        .ok_or(ApiError::InvalidToken)?;

    let subject = token::verify_reset(&app.key, &body.token, &account.password)
        .ok_or(ApiError::InvalidToken)?;

    let hash = hash_password(password).await;
    // Another use of the same link may have got here first.
    if !accounts::replace_master_password(&app.db, &subject, &account.password, &hash).await? {
        return Err(ApiError::InvalidToken);
    }
    tracing::info!("password reset for {}", log_safe(&subject));
    // A completed reset kills every outstanding session, so this is the record
    // that explains why someone was suddenly logged out everywhere.
    commons::audit::record(
        commons::audit::Category::Accounting,
        serde_json::json!({
            "event": "master_password_reset",
            "source": "dashboard",
            "subject": subject,
        }),
    );

    // Every outstanding session and reset link is now dead: both sign over the
    // old hash.
    Ok(StatusCode::NO_CONTENT)
}

/// Reads the subject out of a token *without* trusting it — used only to look
/// up which account's hash to verify the signature against.
fn decode_subject_hint(raw: &str) -> Option<String> {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let decoded = URL_SAFE_NO_PAD.decode(raw).ok()?;
    let joined = String::from_utf8(decoded).ok()?;
    joined.split('|').nth(1).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::SigningKey;

    #[test]
    fn subject_hint_is_extracted_from_a_real_token() {
        let key = SigningKey::new("k");
        let raw = token::issue_reset(&key, "alice@example.com", "hash");
        assert_eq!(
            decode_subject_hint(&raw).as_deref(),
            Some("alice@example.com")
        );
    }

    #[test]
    fn subject_hint_rejects_garbage_without_panicking() {
        assert!(decode_subject_hint("!!!").is_none());
        assert!(decode_subject_hint("").is_none());
    }
}
