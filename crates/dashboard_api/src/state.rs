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
    /// Item id → name/type/icon from the datapack, for the character-items
    /// endpoint. Empty when `GameDataDir` is unset or absent.
    pub items: crate::items::Catalog,
    pub key: SigningKey,
    /// Which browser origins may call the API (see `cors`).
    pub origin_policy: OriginPolicy,
    /// Sends verification / reset links. A no-op that logs when SMTP is
    /// unconfigured, so local development needs no mail server.
    pub mailer: Mailer,
    pub login_limiter: RateLimiter,
    /// Login attempts of one address on one account: what a good login takes
    /// back, and what is still allowed on an account under attack.
    pub login_pair_limiter: RateLimiter,
    pub register_limiter: RateLimiter,
    /// Throttles `/auth/forgot-password`, which sends email: without a cap one
    /// host could bomb an inbox and burn the SES sender reputation.
    pub forgot_limiter: RateLimiter,
    /// Throttle `/auth/resend-verification`, which sends email too: one budget
    /// per account, and a wider one per address for a caller with many accounts.
    pub resend_account_limiter: RateLimiter,
    pub resend_ip_limiter: RateLimiter,
    /// Verifies Turnstile tokens. A pass-everything no-op when the secret is
    /// unconfigured, so local development needs no Cloudflare account.
    pub turnstile: TurnstileVerifier,
    /// Whether to mark cookies `Secure`. Off for plain-HTTP local dev, since a
    /// `Secure` cookie is silently dropped by the browser over http://.
    pub secure_cookies: bool,
    /// Server monitoring (`docs/MONITORING.md`): the poller and `metrics.db`.
    /// `None` when disabled; `/admin/monitor` then answers 503.
    pub monitor: Option<Arc<crate::monitor::Monitor>>,
    /// Log search (`docs/MONITORING.md` §6). `None` when `LogSearchEnabled` is
    /// off; `/admin/logs` then answers 503.
    pub log_search: Option<Arc<crate::logsearch::LogSearch>>,
}

impl App {
    #[must_use]
    pub fn new(db: DatabaseConnection, config: DashboardConfig) -> Self {
        let key = SigningKey::new(&config.session_secret);
        let mut origin_policy = OriginPolicy::parse(&config.allowed_origins);
        // Debug builds whitelist the local dev server, so an SPA on :3000 can
        // call the API cross-origin without editing AllowedOrigins. Exact
        // origins only — no scheme/port wiggle room — and `cfg!` compiles this
        // out of release builds entirely, so production config stays the only
        // authority there.
        if cfg!(debug_assertions) {
            origin_policy.push_exact("http://localhost:3000");
            origin_policy.push_exact("http://127.0.0.1:3000");
        }
        let mailer = Mailer::from_config(&config);
        let login_limiter =
            RateLimiter::new(config.login_rate_limit, config.login_rate_window_secs);
        // Enough for the owner's typos, little for each address of a botnet.
        let login_pair_limiter = RateLimiter::new(3, config.login_rate_window_secs);
        // Registration is rarer than login; a tighter budget over a longer
        // window keeps one host from farming accounts.
        let register_limiter = RateLimiter::new(5, 3600);
        // Same shape and rationale as registration: each request sends a mail.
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

    /// Why this server must not run in production: the captcha or email does not
    /// work, and nobody said it should be off. `main` asks in release builds; a
    /// debug build runs without either.
    ///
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

    /// Replace log search — for tests pointing it at a scratch directory.
    #[must_use]
    pub fn with_log_search(mut self, log_search: Option<Arc<crate::logsearch::LogSearch>>) -> Self {
        self.log_search = log_search;
        self
    }

    /// Attach a running monitor. Separate from [`App::new`] because opening
    /// `metrics.db` is async and optional.
    #[must_use]
    pub fn with_monitor(mut self, monitor: Option<Arc<crate::monitor::Monitor>>) -> Self {
        self.monitor = monitor;
        self
    }
}
