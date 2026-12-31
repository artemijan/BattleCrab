use std::sync::Arc;

use entities::sea_orm::DatabaseConnection;

use crate::auth::SigningKey;
use crate::auth::ratelimit::RateLimiter;
use crate::config::{DashboardConfig, OFF, SMTP_HOST_ENV, TURNSTILE_SECRET_ENV};
use crate::cors::OriginPolicy;
use crate::mail::Mailer;
use crate::turnstile::TurnstileVerifier;

pub type AppState = Arc<App>;

pub struct App {
    pub db: DatabaseConnection,
    pub config: DashboardConfig,
    pub items: crate::items::Catalog,
    pub key: SigningKey,
    pub origin_policy: OriginPolicy,
    pub mailer: Mailer,
    pub login_limiter: RateLimiter,
    pub login_pair_limiter: RateLimiter,
    pub register_limiter: RateLimiter,
    pub forgot_limiter: RateLimiter,
    pub resend_account_limiter: RateLimiter,
    pub resend_ip_limiter: RateLimiter,
    pub turnstile: TurnstileVerifier,
    /// A `Secure` cookie is silently dropped by the browser over http.
    pub secure_cookies: bool,
    pub monitor: Option<Arc<crate::monitor::Monitor>>,
    pub log_search: Option<Arc<crate::logsearch::LogSearch>>,
}

impl App {
    #[must_use]
    pub fn new(db: DatabaseConnection, config: DashboardConfig) -> Self {
        let key = SigningKey::new(&config.session_secret);
        let mut origin_policy = OriginPolicy::parse(&config.allowed_origins);
        // Debug builds only: `cfg!` keeps the dev origins out of release
        // builds.
        if cfg!(debug_assertions) {
            origin_policy.push_exact("http://localhost:3000");
            origin_policy.push_exact("http://127.0.0.1:3000");
        }
        let mailer = Mailer::from_config(&config);
        let login_limiter =
            RateLimiter::new(config.login_rate_limit, config.login_rate_window_secs);
        let login_pair_limiter = RateLimiter::new(3, config.login_rate_window_secs);
        let register_limiter = RateLimiter::new(5, 3600);
        let forgot_limiter = RateLimiter::new(5, 3600);
        let resend_account_limiter = RateLimiter::new(3, 3600);
        let resend_ip_limiter = RateLimiter::new(10, 3600);
        let turnstile = TurnstileVerifier::from_config(&config);
        let secure_cookies = config.public_base_url.starts_with("https://");
        let items = crate::items::Catalog::load(&config.game_data_dir);
        let log_search = crate::logsearch::LogSearch::from_config(&config);
        Self {
            db,
            config,
            items,
            key,
            origin_policy,
            mailer,
            login_limiter,
            login_pair_limiter,
            register_limiter,
            forgot_limiter,
            resend_account_limiter,
            resend_ip_limiter,
            turnstile,
            secure_cookies,
            monitor: None,
            log_search,
        }
    }

    /// # Errors
    ///
    /// What is missing, and how to set it or turn it off.
    pub fn check_services(&self) -> Result<(), String> {
        let mut problems = Vec::new();
        if !self.turnstile.is_enabled() && !self.config.captcha_off {
            problems.push(format!(
                "The captcha has no secret: ${TURNSTILE_SECRET_ENV} is unset or empty.\n\
                 Set it, or run without a captcha:  {TURNSTILE_SECRET_ENV}={OFF}"
            ));
        }
        if !self.mailer.is_enabled() && !self.config.email_off {
            let missing = self.config.missing_smtp_vars();
            let reason = if missing.is_empty() {
                "the settings are not valid, see the error in the log".to_string()
            } else {
                format!("unset or empty: {}", missing.join(", "))
            };
            problems.push(format!(
                "Email cannot be sent: {reason}.\n\
                 Set it up, or run without email:  {SMTP_HOST_ENV}={OFF}"
            ));
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n\n"))
        }
    }

    #[must_use]
    pub fn with_log_search(mut self, log_search: Option<Arc<crate::logsearch::LogSearch>>) -> Self {
        self.log_search = log_search;
        self
    }

    #[must_use]
    pub fn with_monitor(mut self, monitor: Option<Arc<crate::monitor::Monitor>>) -> Self {
        self.monitor = monitor;
        self
    }
}
