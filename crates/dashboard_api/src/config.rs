//! The env prefix comes from the config file's path
//! (`DIST_GAME_CONFIG_DASHBOARD_`), so moving the file renames the variables.

use std::ops::RangeInclusive;

use commons::config::{PropertiesParser, parse_number};

pub const DASHBOARD_CONFIG_FILE: &str = "dist/game/config/Dashboard.ini";

/// Read from the environment only, never from the committed config file.
pub const SESSION_SECRET_ENV: &str = "DASHBOARD_SESSION_SECRET";

pub const MIN_SESSION_SECRET_LEN: usize = 32;

/// Debug builds only; release builds refuse to boot without the env var.
pub const DEBUG_FALLBACK_SESSION_SECRET: &str =
    "battlecrab-debug-build-fallback-secret-do-not-use-in-production";

/// SMTP is configured by environment only. With Amazon SES these are SES SMTP
/// credentials, not AWS access keys.
pub const SMTP_HOST_ENV: &str = "DASHBOARD_SMTP_HOST";
pub const SMTP_PORT_ENV: &str = "DASHBOARD_SMTP_PORT";
pub const SMTP_FROM_ENV: &str = "DASHBOARD_SMTP_FROM";
pub const SMTP_USERNAME_ENV: &str = "DASHBOARD_SMTP_USERNAME";
pub const SMTP_PASSWORD_ENV: &str = "DASHBOARD_SMTP_PASSWORD";

pub const SMTP_ENV_VARS: [&str; 5] = [
    SMTP_HOST_ENV,
    SMTP_PORT_ENV,
    SMTP_FROM_ENV,
    SMTP_USERNAME_ENV,
    SMTP_PASSWORD_ENV,
];

/// Ini keys that are no longer read; their presence is reported.
pub const OBSOLETE_SMTP_INI_KEYS: [&str; 6] = [
    "SmtpHost",
    "SmtpPort",
    "SmtpFrom",
    "SmtpUsername",
    "SmtpPassword",
    "SmtpUser",
];

const DEFAULT_SMTP_FROM: &str = "BattleCrab <no-reply@battlecrab.com>";

pub const TURNSTILE_SECRET_ENV: &str = "DASHBOARD_TURNSTILE_SECRET";

/// Runs a release build without the captcha or email; a merely missing variable
/// stops it, so a lost secret cannot open registration to bots.
pub const OFF: &str = "off";

fn value_or_off(raw: &str) -> (String, bool) {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case(OFF) {
        (String::new(), true)
    } else {
        (raw.to_string(), false)
    }
}

pub const ALERT_WEBHOOK_ENV: &str = "DASHBOARD_ALERT_WEBHOOK";

#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of the dashboard config"
)]
pub struct DashboardConfig {
    pub bind_address: String,
    pub port: u16,

    /// `host:port`. Empty disables the probe and the status reports offline.
    /// Never derive liveness from the database: a crashed server leaves
    /// `characters.online` set.
    pub status_channel_address: String,

    pub monitor_targets: String,
    /// A relative path resolves against the executable's directory.
    pub metrics_database: String,
    pub metrics_poll_seconds: u64,
    pub metrics_retention_days: u64,

    pub log_search_enabled: bool,
    pub log_search_max_bytes: u64,
    pub log_search_timeout_ms: u64,
    pub log_search_concurrency: usize,

    pub public_base_url: String,

    pub site_base_url: String,

    /// A bare domain means it and its subdomains over HTTPS; an entry with a
    /// scheme is exact. Never a wildcard, as the API is credentialed.
    pub allowed_origins: String,

    pub game_data_dir: String,

    /// Must be the same database the game servers use.
    pub database_url: String,
    pub database_max_connections: u32,

    /// Environment only. Regenerating it ends every session and reset link.
    pub session_secret: String,
    pub session_ttl_days: i64,

    pub registration_enabled: bool,
    pub min_password_length: usize,
    pub max_password_length: usize,
    pub max_login_length: usize,

    pub max_game_accounts: usize,

    pub login_rate_limit: u32,
    pub login_rate_window_secs: u64,

    /// Minimum `accessLevel` of a master account for `/admin`; promotion is
    /// done by hand in the database.
    pub admin_access_level: i32,

    pub smtp_host: String,
    pub email_off: bool,
    /// 465 and 2465 are TLS from the first byte; the others use STARTTLS.
    pub smtp_port: u16,
    pub smtp_from: String,
    pub smtp_username: String,
    pub smtp_password: String,

    pub turnstile_secret: String,
    pub captcha_off: bool,

    pub alert_webhook: String,
}

impl DashboardConfig {
    pub fn load() -> Self {
        let p = PropertiesParser::load(DASHBOARD_CONFIG_FILE);

        for key in OBSOLETE_SMTP_INI_KEYS {
            if p.contains_key(key) {
                tracing::error!(
                    "{} defines {key} — it is IGNORED. All SMTP settings come from the \
                     environment now ({}). Remove the key{}",
                    DASHBOARD_CONFIG_FILE,
                    SMTP_ENV_VARS.join(", "),
                    if key.contains("assword") || key.contains("ser") {
                        ", and rotate the credential if it was ever committed."
                    } else {
                        "."
                    },
                );
            }
        }

        if p.contains_key("SessionSecret") {
            tracing::error!(
                "{} defines SessionSecret — it is IGNORED (the secret comes from ${} only). \
                 Remove the key, and rotate the value if it was ever committed.",
                DASHBOARD_CONFIG_FILE,
                SESSION_SECRET_ENV,
            );
        }

        if p.contains_key("TurnstileSecret") {
            tracing::error!(
                "{} defines TurnstileSecret — it is IGNORED (the secret comes from ${} only). \
                 Remove the key, and rotate the value if it was ever committed.",
                DASHBOARD_CONFIG_FILE,
                TURNSTILE_SECRET_ENV,
            );
        }

        let (smtp_host, email_off) =
            value_or_off(&std::env::var(SMTP_HOST_ENV).unwrap_or_default());
        let (turnstile_secret, captcha_off) =
            value_or_off(&std::env::var(TURNSTILE_SECRET_ENV).unwrap_or_default());

        Self {
            bind_address: p.get_string("BindAddress", "0.0.0.0"),
            port: p.get_number("Port", 8080),
            public_base_url: p.get_string("PublicBaseUrl", "http://localhost:8080"),
            site_base_url: p.get_string("SiteBaseUrl", "https://battlecrab.com"),
            allowed_origins: p.get_string("AllowedOrigins", "battlecrab.com"),

            game_data_dir: p.get_string("GameDataDir", "dist/game"),

            database_url: p.get_string(
                "URL",
                "jdbc:sqlite:salvation.db?journal_mode=WAL&busy_timeout=5000",
            ),
            status_channel_address: p.get_string("StatusChannelAddress", "127.0.0.1:7778"),
            monitor_targets: p.get_string(
                "MonitorTargets",
                "game_server=127.0.0.1:7779,login_server=127.0.0.1:7780",
            ),
            metrics_database: p.get_string("MetricsDatabase", "metrics.db"),
            metrics_poll_seconds: u64::from(p.get_number::<u32>("MetricsPollSeconds", 5)).max(1),
            metrics_retention_days: u64::from(p.get_number::<u32>("MetricsRetentionDays", 7))
                .max(1),
            log_search_enabled: p.get_bool("LogSearchEnabled", true),
            log_search_max_bytes: p
                .get_number::<u64>("LogSearchMaxBytes", 256 * 1024 * 1024)
                .max(1),
            log_search_timeout_ms: p.get_number::<u64>("LogSearchTimeoutMs", 3000).max(1),
            log_search_concurrency: p.get_number::<usize>("LogSearchConcurrency", 2).max(1),
            database_max_connections: p.get_number::<u32>("MaximumDatabaseConnections", 5).max(1),

            session_secret: std::env::var(SESSION_SECRET_ENV).unwrap_or_else(|_| {
                if cfg!(debug_assertions) {
                    tracing::warn!(
                        "${SESSION_SECRET_ENV} not set — using the fixed debug-build \
                         fallback key. Fine for local dev; release builds refuse to boot."
                    );
                    DEBUG_FALLBACK_SESSION_SECRET.to_string()
                } else {
                    String::new()
                }
            }),
            session_ttl_days: i64::from(p.get_int("SessionTtlDays", 7)),

            registration_enabled: p.get_bool("RegistrationEnabled", true),
            min_password_length: or_no_limit(p.get_int("MinPasswordLength", 8)),
            max_password_length: or_no_limit(p.get_int("MaxPasswordLength", 45)),
            max_login_length: or_no_limit(p.get_int("MaxLoginLength", 45)),
            max_game_accounts: p.get_number::<usize>("MaxGameAccounts", 5).max(1),

            login_rate_limit: p.get_number("LoginRateLimit", 10),
            login_rate_window_secs: p.get_number("LoginRateWindowSecs", 300),

            // `.max(1)`: zero or less would make every account an admin.
            admin_access_level: p.get_int("AdminAccessLevel", 100).max(1),

            smtp_host,
            email_off,
            // A malformed port is not replaced by the default: a typo must be
            // reported.
            smtp_port: match std::env::var(SMTP_PORT_ENV) {
                Ok(v) if !v.trim().is_empty() => parse_number(SMTP_PORT_ENV, v.trim())
                    .unwrap_or_else(|| {
                        tracing::error!("${SMTP_PORT_ENV} is not a port number: {v:?} — using 587");
                        587
                    }),
                _ => 587,
            },
            smtp_from: std::env::var(SMTP_FROM_ENV)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_SMTP_FROM.to_string()),
            smtp_username: std::env::var(SMTP_USERNAME_ENV).unwrap_or_default(),
            smtp_password: std::env::var(SMTP_PASSWORD_ENV).unwrap_or_default(),

            turnstile_secret,
            captcha_off,
            alert_webhook: std::env::var(ALERT_WEBHOOK_ENV).unwrap_or_default(),
        }
    }

    #[must_use]
    pub fn password_length(&self) -> RangeInclusive<usize> {
        self.min_password_length..=self.max_password_length
    }

    #[must_use]
    pub fn missing_smtp_vars(&self) -> Vec<&'static str> {
        [
            (SMTP_HOST_ENV, &self.smtp_host),
            (SMTP_USERNAME_ENV, &self.smtp_username),
            (SMTP_PASSWORD_ENV, &self.smtp_password),
        ]
        .into_iter()
        .filter(|(_, value)| value.trim().is_empty())
        .map(|(name, _)| name)
        .collect()
    }
}

/// Below zero is no limit: any length as a maximum, none as a minimum, so a
/// typo cannot allow empty passwords.
fn or_no_limit(length: i32) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX)
}

/// # Errors
///
/// When the secret is empty or too short.
pub fn validate_session_secret(secret: &str) -> Result<(), String> {
    if secret.is_empty() {
        return Err(format!(
            "${SESSION_SECRET_ENV} is not set.\n\n\
             The session signing key is read from the environment only — never from \
             {DASHBOARD_CONFIG_FILE}, which is committed to the repository.\n\n\
             Generate one:    openssl rand -hex 32\n\
             Then export it:  {SESSION_SECRET_ENV}=<value>\n\n\
             It must stay the same across restarts; changing it invalidates every session \
             and every outstanding password-reset link."
        ));
    }

    if secret.chars().count() < MIN_SESSION_SECRET_LEN {
        return Err(format!(
            "${SESSION_SECRET_ENV} is too short ({} chars, minimum {MIN_SESSION_SECRET_LEN}).\n\
             A short key can be brute-forced, which would let an attacker forge session \
             cookies and password-reset links.\n\n\
             Generate one:    openssl rand -hex 32",
            secret.chars().count(),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod secret_tests {
    use super::*;

    #[test]
    fn a_session_secret_needs_the_least_number_of_characters() {
        // Long enough in bytes but not in characters.
        let multibyte = "é".repeat(MIN_SESSION_SECRET_LEN - 1);
        assert!(multibyte.len() >= MIN_SESSION_SECRET_LEN);
        for (what, secret, ok) in [
            ("short", "tooshort".to_string(), false),
            ("one short", "a".repeat(MIN_SESSION_SECRET_LEN - 1), false),
            ("multi-byte", multibyte, false),
            ("at the floor", "a".repeat(MIN_SESSION_SECRET_LEN), true),
            ("`openssl rand -hex 32`", "0123456789abcdef".repeat(4), true),
        ] {
            assert_eq!(validate_session_secret(&secret).is_ok(), ok, "{what}");
        }

        let err = validate_session_secret("").unwrap_err();
        assert!(err.contains(SESSION_SECRET_ENV));
        assert!(err.contains("openssl rand -hex 32"));
    }

    #[test]
    fn the_debug_fallback_passes_validation() {
        assert!(validate_session_secret(DEBUG_FALLBACK_SESSION_SECRET).is_ok());
    }

    /// The shipped ini must define no SMTP key: a key there would be silently
    /// ignored.
    #[test]
    fn the_shipped_ini_defines_no_smtp_keys() {
        let ini = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/Dashboard.ini"
        ))
        .expect("dist/game/config/Dashboard.ini should be readable");

        for line in ini.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            for key in OBSOLETE_SMTP_INI_KEYS {
                assert!(
                    !line.starts_with(key),
                    "Dashboard.ini still defines {key} ({line:?}) — SMTP is environment-only; \
                     see {} ",
                    SMTP_ENV_VARS.join(", "),
                );
            }
            assert!(
                !line.starts_with("TurnstileSecret"),
                "Dashboard.ini defines TurnstileSecret ({line:?}) — the captcha secret is \
                 environment-only; see ${TURNSTILE_SECRET_ENV}",
            );
        }
    }

    #[test]
    fn only_the_word_off_is_off() {
        assert_eq!(value_or_off(" Off "), (String::new(), true));
        assert_eq!(value_or_off(""), (String::new(), false));
        assert_eq!(value_or_off("0x4AAA"), ("0x4AAA".to_string(), false));
    }
}
