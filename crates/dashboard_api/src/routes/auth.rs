//! Everything here operates on master accounts (`login IS NULL`), identified by
//! email.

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
    MAX_EMAIL_LENGTH, SignedIn, client_ip, log_safe, validate_email, validate_password,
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
    /// Register requires it when the verifier is on; login only once the rate
    /// limiter rejects.
    #[serde(default)]
    pub captcha_token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub email: Option<String>,
    pub is_verified: bool,
    pub is_admin: bool,
}

impl AccountView {
    #[must_use]
    pub fn new(account: &accounts::Account, config: &crate::config::DashboardConfig) -> Self {
        AccountView {
            email: account.email.clone(),
            is_verified: account.is_verified(),
            is_admin: account.access_level >= config.admin_access_level,
        }
    }
}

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

/// A delivery failure is only logged: the registration itself succeeded.
async fn send_verification(app: &AppState, email: &str) {
    let raw = token::issue_verify_email(&app.key, email);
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

fn audit_accounting(event: &str, key: &str, account: &str) {
    commons::audit::record(
        commons::audit::Category::Accounting,
        serde_json::json!({
            "event": event,
            "source": "dashboard",
            key: account,
        }),
    );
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
    // Captcha before the limiter, so a fumbled widget does not burn the tight
    // budget. Tokens are single-use.
    app.turnstile
        .verify(body.captcha_token.as_deref(), Some(&ip))
        .await?;

    if !app.register_limiter.check(&ip) {
        return Err(ApiError::RateLimited);
    }

    let email = validate_email(&body.email)?;
    let password = validate_password(&body.password, app.config.password_length())?;

    let hash = hash_password(password).await;
    let account = accounts::create_master(&app.db, &email, &hash).await?;
    tracing::info!("registered master account {}", log_safe(&email));
    audit_accounting("master_account_registered", "email", &email);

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
    // Not `validate_email`: stricter rules would turn a login for an older
    // address into a 400. An impossible address is still refused before it
    // becomes a limiter key.
    let email = accounts::normalize_email(&body.email);
    if email.len() > MAX_EMAIL_LENGTH {
        return Err(ApiError::InvalidCredentials);
    }

    // Limited per IP and per account. The account's budget is charged even when
    // the IP is over its own; only a new account key is not added then, or one
    // address could fill the table.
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
    // owner: with a verifier it costs a captcha, without one each IP keeps a
    // few tries of its own.
    let captcha = app.turnstile.is_enabled();
    if !ip_ok || (!account_ok && (captcha || !pair_ok)) {
        // With no verifier the limiter stays a hard stop: a missing env var
        // must not become a bypass.
        if !captcha {
            tracing::warn!("rate limited login for {} from {ip}", log_safe(&email));
            return Err(ApiError::RateLimited);
        }
        // A valid single-use token buys exactly this attempt past the limiter.
        tracing::warn!(
            "rate limited login for {} from {ip} — demanding a captcha",
            log_safe(&email)
        );
        app.turnstile
            .verify(body.captcha_token.as_deref(), Some(&ip))
            .await?;
    }

    // Master lookup only: a game account shares the address, and its password
    // must not open the owner's dashboard.
    let account = accounts::find_master_by_email(&app.db, &email).await?;

    // Verify even when the account is missing, so response time does not reveal
    // which addresses exist.
    let stored = account.as_ref().map_or_default(|a| a.password.clone());
    let ok = verify_password(&body.password, &stored).await;

    let Some(account) = account.filter(|_| ok) else {
        return Err(ApiError::InvalidCredentials);
    };

    // Checked only after the password verified, so it does not leak which
    // addresses exist.
    if account.access_level < 0 {
        return Err(ApiError::AccountBanned);
    }

    // Only this IP's attempts on this account are given back: a login of one's
    // own must not buy more guesses at others.
    let spent = app.login_pair_limiter.take(&pair_key);
    app.login_limiter.refund(&ip_key, spent);
    app.login_limiter.refund(&account_key, spent);

    let hash = upgraded_hash(&app, &account, &body.password).await?;

    let headers = session_headers(&app, account.subject(), &hash)?;
    let view = AccountView::new(&account, &app.config);
    Ok((headers, Json(view)))
}

/// An old-kind hash is replaced by a salted one first, which ends the account's
/// other sessions once (they sign over the hash).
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
        Err(e) => {
            tracing::warn!("no salted hash for {}: {e}", log_safe(subject));
            return Ok(account.password.clone());
        }
    }
    // Changed since it was read: by another login's upgrade, or a password
    // change, after which this password is no longer good.
    let current = accounts::find_master_by_email(&app.db, subject)
        .await?
        .ok_or(ApiError::InvalidCredentials)?;
    if !verify_password(password, &current.password).await {
        return Err(ApiError::InvalidCredentials);
    }
    Ok(current.password)
}

async fn logout(State(app): State<AppState>) -> ApiResult<impl IntoResponse> {
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        HeaderValue::from_str(&cookie::clear(app.secure_cookies))
            .map_err(|_| ApiError::BadRequest("invalid session".into()))?,
    );
    Ok((headers, StatusCode::NO_CONTENT))
}

async fn me(me: SignedIn) -> ApiResult<Json<AccountView>> {
    Ok(Json(AccountView::new(&me.account, &me.app.config)))
}

/// Limited per IP and per account: anyone can register someone else's address,
/// and each request mails it.
async fn resend_verification(
    SignedIn { app, account }: SignedIn,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    if account.is_verified() {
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
    // Both gates come before the lookup and do not depend on whether the
    // address exists, so neither enumerates accounts.
    let ip = client_ip(&headers, &peer);
    app.turnstile
        .verify(body.captcha_token.as_deref(), Some(&ip))
        .await?;
    if !app.forgot_limiter.check(&ip) {
        return Err(ApiError::RateLimited);
    }

    // Always 202 whether or not the address exists, or this enumerates
    // accounts.
    if let Some(account) = accounts::find_master_by_email(&app.db, &body.email).await? {
        let subject = account.subject().to_string();
        let raw = token::issue_reset(&app.key, &subject, &account.password);
        let link = format!("{}/reset-password?token={raw}", app.config.site_base_url);

        // A delivery failure must not change the response: that would reveal
        // whether the address exists.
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

    // The address in the token is trusted only after the HMAC verifies against
    // the account's current hash.
    let claimed = decode_subject_hint(&body.token).ok_or(ApiError::InvalidToken)?;
    let account = accounts::find_master_by_email(&app.db, &claimed)
        .await?
        .ok_or(ApiError::InvalidToken)?;

    let subject = token::verify_reset(&app.key, &body.token, &account.password)
        .ok_or(ApiError::InvalidToken)?;

    let hash = hash_password(password).await;
    if !accounts::replace_master_password(&app.db, &subject, &account.password, &hash).await? {
        return Err(ApiError::InvalidToken);
    }
    tracing::info!("password reset for {}", log_safe(&subject));
    audit_accounting("master_password_reset", "subject", &subject);

    Ok(StatusCode::NO_CONTENT)
}

/// Reads the subject without trusting it, only to find which hash to verify
/// against.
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
