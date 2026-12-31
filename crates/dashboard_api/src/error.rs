use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),

    /// Never distinguish "no such account" from "wrong password".
    #[error("invalid credentials")]
    InvalidCredentials,

    #[error("authentication required")]
    Unauthorized,

    #[error("username is already taken")]
    LoginTaken,

    /// Reveals which addresses are registered, knowingly; the password-reset
    /// flow stays non-enumerating.
    #[error("an account already exists for that email address")]
    EmailTaken,

    #[error("please confirm your email address first")]
    EmailNotVerified,

    #[error("you can have at most {0} game accounts")]
    TooManyGameAccounts(usize),

    #[error("registration is currently disabled")]
    RegistrationDisabled,

    #[error("you don't have permission to do that")]
    Forbidden,

    /// Only returned after the password verified, so it cannot enumerate
    /// accounts.
    #[error("this account is suspended")]
    AccountBanned,

    #[error("not found")]
    NotFound,

    #[error("too many attempts, try again later")]
    RateLimited,

    #[error("please complete the captcha and try again")]
    CaptchaRequired,

    #[error("captcha verification failed, please try again")]
    CaptchaFailed,

    #[error("this link is invalid or has expired")]
    InvalidToken,

    #[error("{0}")]
    Unavailable(&'static str),

    #[error("{0}")]
    Upstream(String),

    #[error("internal error")]
    Internal(#[from] anyhow_lite::Error),
}

pub mod anyhow_lite {
    #[derive(Debug, thiserror::Error)]
    #[error("{0}")]
    pub struct Error(pub String);
}

impl From<entities::sea_orm::DbErr> for ApiError {
    fn from(e: entities::sea_orm::DbErr) -> Self {
        // The message is logged, never returned: it can carry SQL and paths.
        tracing::error!("database error: {e}");
        ApiError::Internal(anyhow_lite::Error("database error".into()))
    }
}

impl From<crate::turnstile::CaptchaError> for ApiError {
    fn from(e: crate::turnstile::CaptchaError) -> Self {
        use crate::turnstile::CaptchaError;
        match e {
            CaptchaError::Missing => ApiError::CaptchaRequired,
            // Fail closed: an unreachable siteverify answers like a bad token.
            CaptchaError::Rejected | CaptchaError::Unavailable => ApiError::CaptchaFailed,
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        // The message is logged, never returned: it can carry SQL and paths.
        tracing::error!("database error: {e}");
        ApiError::Internal(anyhow_lite::Error("database error".into()))
    }
}

impl ApiError {
    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            ApiError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            ApiError::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            ApiError::LoginTaken => (StatusCode::CONFLICT, "login_taken"),
            ApiError::EmailTaken => (StatusCode::CONFLICT, "email_taken"),
            ApiError::EmailNotVerified => (StatusCode::FORBIDDEN, "email_not_verified"),
            ApiError::TooManyGameAccounts(_) => (StatusCode::CONFLICT, "too_many_game_accounts"),
            ApiError::RegistrationDisabled => (StatusCode::FORBIDDEN, "registration_disabled"),
            ApiError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            ApiError::AccountBanned => (StatusCode::FORBIDDEN, "account_banned"),
            ApiError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            ApiError::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            ApiError::CaptchaRequired => (StatusCode::TOO_MANY_REQUESTS, "captcha_required"),
            ApiError::CaptchaFailed => (StatusCode::FORBIDDEN, "captcha_failed"),
            ApiError::InvalidToken => (StatusCode::BAD_REQUEST, "invalid_token"),
            ApiError::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            ApiError::Upstream(_) => (StatusCode::BAD_GATEWAY, "upstream"),
            ApiError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.parts();
        let message = self.to_string();
        (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
