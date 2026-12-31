//! Dashboard config, read from `dist/game/config/Dashboard.ini` through the
//! same `PropertiesParser` the login and game servers use.
//!
//! Every key can be overridden by an environment variable, which is how secrets
//! get injected in Docker/helm. `PropertiesParser` derives the variable name
//! from the *config file path*, not from the crate name — so the prefix here is
//! `DIST_GAME_CONFIG_DASHBOARD_`, e.g.
//! `DIST_GAME_CONFIG_DASHBOARD_SESSIONSECRET`. Moving this file changes the
//! variable names.

use std::ops::RangeInclusive;

use commons::config::{PropertiesParser, parse_port};
use commons::unsigned::ToUnsigned;

pub const DASHBOARD_CONFIG_FILE: &str = "dist/game/config/Dashboard.ini";

/// The only place the session signing key is read from.
///
/// A dedicated variable rather than `PropertiesParser`'s path-derived override
/// (`DIST_GAME_CONFIG_DASHBOARD_SESSIONSECRET`), because this value must not be
/// settable from the config file at all — the point is that there is no
/// file-shaped path for it to leak through.
pub const SESSION_SECRET_ENV: &str = "DASHBOARD_SESSION_SECRET";

/// Minimum accepted length for the signing key.
///
/// 32 hex chars is 128 bits, the floor for an HMAC key that guards session
/// cookies. `openssl rand -hex 32` produces 64.
pub const MIN_SESSION_SECRET_LEN: usize = 32;

/// Fixed signing key **debug builds** fall back to when `$DASHBOARD_SESSION_SECRET`
/// is unset, so `cargo run` needs no environment. Being a constant it is also
/// stable across restarts, so dev sessions survive a rebuild.
///
/// Never used by release builds — they refuse to boot without the env var, and
/// the value is obviously non-secret on purpose: anyone who finds it in a
/// production cookie knows exactly what went wrong.
pub const DEBUG_FALLBACK_SESSION_SECRET: &str =
    "battlecrab-debug-build-fallback-secret-do-not-use-in-production";

/// The **entire** SMTP configuration is environment-only — not just the
/// credentials.
///
/// The secrets have to be, because `Dashboard.ini` is committed. The host, port
/// and from-address moved out for a different reason: the deploy script used to
/// write them into the remote ini with `sed "s|^SmtpHost.*|...|"`, which exits
/// 0 having changed nothing when the key is absent. A remote ini seeded before
/// those keys existed therefore never received them, and mail stayed silently
/// disabled while the deploy reported success. With no ini key to miss, the
/// value either arrives in the environment or is visibly absent at boot.
///
/// With Amazon SES the username/password are **SES SMTP credentials** (SES
/// console -> SMTP settings -> Create SMTP credentials), not AWS access keys.
/// SES derives the SMTP password from a secret access key; pasting the access
/// key itself is a common and confusing failure.
pub const SMTP_HOST_ENV: &str = "DASHBOARD_SMTP_HOST";
pub const SMTP_PORT_ENV: &str = "DASHBOARD_SMTP_PORT";
pub const SMTP_FROM_ENV: &str = "DASHBOARD_SMTP_FROM";
pub const SMTP_USERNAME_ENV: &str = "DASHBOARD_SMTP_USERNAME";
pub const SMTP_PASSWORD_ENV: &str = "DASHBOARD_SMTP_PASSWORD";

/// Every SMTP variable, for the boot diagnostics. Kept in one place so a newly
/// added one cannot be left out of the "what is missing" report.
pub const SMTP_ENV_VARS: [&str; 5] = [
    SMTP_HOST_ENV,
    SMTP_PORT_ENV,
    SMTP_FROM_ENV,
    SMTP_USERNAME_ENV,
    SMTP_PASSWORD_ENV,
];

/// Ini keys that used to configure SMTP. Presence now means a stale config that
/// is being silently ignored, which is worth saying out loud.
pub const OBSOLETE_SMTP_INI_KEYS: [&str; 6] = [
    "SmtpHost",
    "SmtpPort",
    "SmtpFrom",
    "SmtpUsername",
    "SmtpPassword",
    "SmtpUser",
];

/// Default envelope sender, used when `DASHBOARD_SMTP_FROM` is unset.
const DEFAULT_SMTP_FROM: &str = "BattleCrab <no-reply@battlecrab.com>";

/// Cloudflare Turnstile secret key. Environment-only for the same reason as
/// `SESSION_SECRET_ENV`: `Dashboard.ini` is committed, and a secret placed in
/// it is one `git add` away from living in history forever. Without it the
/// captcha is disabled (`turnstile::TurnstileVerifier` passes everything); see
/// [`OFF`].
///
/// The matching *site* key is public and lives in the SPA build
/// (`TURNSTILE_SITE_KEY` → `web/dashboard/build.ts`); the server never needs it.
pub const TURNSTILE_SECRET_ENV: &str = "DASHBOARD_TURNSTILE_SECRET";

/// The value of `DASHBOARD_TURNSTILE_SECRET` or `DASHBOARD_SMTP_HOST` that runs
/// a release build without the captcha or without email. A variable that is
/// only missing stops it (`state::App::check_services`): a lost secret would
/// otherwise open registration to bots and write reset links to the log.
pub const OFF: &str = "off";

/// Reads a variable that may say [`OFF`]: its value, and whether it did.
fn value_or_off(raw: &str) -> (String, bool) {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case(OFF) {
        (String::new(), true)
    } else {
        (raw.to_string(), false)
    }
}

/// Environment variable holding the webhook alerts go to (`alerts`): Discord,
/// Slack or Telegram. Environment-only, because whoever has the address can
/// post there. Unset means no alerts.
pub const ALERT_WEBHOOK_ENV: &str = "DASHBOARD_ALERT_WEBHOOK";

#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of the dashboard config"
)]
pub struct DashboardConfig {
    pub bind_address: String,
    pub port: u16,

    /// `StatusChannelAddress` — the login server's internal status channel
    /// (`host:port`). Empty disables the probe, and `/server/status` then falls
    /// back to reporting offline rather than guessing from the database.
    ///
    /// This is the *only* accurate liveness source available to the dashboard:
    /// a crashed game server leaves its `characters.online` rows set, so a
    /// DB-derived count keeps ticking for a server that is gone.
    pub status_channel_address: String,

    /// `MonitorTargets` — `service=host:port` pairs, comma-separated: the game
    /// and login servers' monitor channels (`docs/MONITORING.md` §4). Empty
    /// disables the poller, and the `/admin/monitor` endpoints answer 503.
    pub monitor_targets: String,
    /// `MetricsDatabase` — the dashboard-owned SQLite file samples are stored
    /// in (§3). A relative path resolves against the *executable's* directory,
    /// exactly like the game database's `URL` — not the working directory.
    pub metrics_database: String,
    /// `MetricsPollSeconds` — how often the monitor channels are polled.
    pub metrics_poll_seconds: u64,
    /// `MetricsRetentionDays` — samples older than this are pruned hourly.
    pub metrics_retention_days: u64,

    /// `LogSearchEnabled` — admins may search the services' log files
    /// (`docs/MONITORING.md` §6). Each server searches its own, over its
    /// monitor channel; off, `/admin/logs` answers 503.
    pub log_search_enabled: bool,
    /// `LogSearchMaxBytes` — bytes one search request may read.
    pub log_search_max_bytes: u64,
    /// `LogSearchTimeoutMs` — wall-clock budget of one search request.
    pub log_search_timeout_ms: u64,
    /// `LogSearchConcurrency` — searches running at once; more get a 429.
    pub log_search_concurrency: usize,

    /// The API's own public origin (e.g. `https://api.battlecrab.com`).
    /// Only decides whether session cookies get the `Secure` flag.
    pub public_base_url: String,

    /// Where the SPA is served (e.g. `https://battlecrab.com`).
    ///
    /// Distinct from `public_base_url` because password-reset and email
    /// verification links must land on *frontend* routes; pointing them at the
    /// API host would hand the user a URL with no page behind it.
    pub site_base_url: String,

    /// Browser origins allowed to call this API with credentials, as the raw
    /// config string. Parsed by `cors::OriginPolicy`, which is where the
    /// matching rules and their tests live.
    ///
    /// A bare domain means that domain and its subdomains over HTTPS; an entry
    /// with a scheme is matched exactly. Never a wildcard: with
    /// `Access-Control-Allow-Credentials` browsers reject `*`, and accepting
    /// arbitrary origins would let any site drive a logged-in user's account.
    pub allowed_origins: String,

    /// The game server's data root (the directory holding `data/`), for the
    /// item definitions the character-items endpoint enriches from. Empty
    /// disables the catalog; items then come back with placeholder names.
    pub game_data_dir: String,

    /// Must point at the *same* SQLite file the login/game servers use — a
    /// stale copy would silently create accounts nobody can log in with.
    pub database_url: String,
    pub database_max_connections: u32,

    /// HMAC key for session cookies and password-reset / email-verification
    /// tokens.
    ///
    /// Read from the `DASHBOARD_SESSION_SECRET` environment variable **only**,
    /// never from `Dashboard.ini`. That file is committed to the repository, so
    /// a secret placed in it is one `git add` away from living in history
    /// forever — and from being copied to every clone and CI runner.
    ///
    /// Must also be stable across restarts: regenerating it invalidates every
    /// session and every outstanding reset link.
    pub session_secret: String,
    pub session_ttl_days: i64,

    pub registration_enabled: bool,
    pub min_password_length: usize,
    pub max_password_length: usize,
    pub max_login_length: usize,

    /// How many game accounts one master account may own.
    ///
    /// A cap is needed because creating them is authenticated and otherwise
    /// unbounded: one signed-in user could fill the `accounts` table on their
    /// own. It is also the server's multiboxing policy in practice.
    pub max_game_accounts: usize,

    /// Login attempts per account/IP before the limiter starts rejecting.
    /// Load-bearing: throttling is the primary defence against online guessing
    /// (DASHBOARD.md §5.2).
    pub login_rate_limit: u32,
    pub login_rate_window_secs: u64,

    /// Minimum `accounts.accessLevel` a *master* account needs to reach the
    /// `/admin` API. Defaults to 100 — "Master" in the game's AccessLevels.xml —
    /// so lower GM tiers get nothing until this is deliberately lowered.
    ///
    /// There is no way to set an access level through the dashboard itself;
    /// promotion is a manual `UPDATE accounts SET accessLevel = 100 WHERE login
    /// IS NULL AND email = '…'` by someone who already has DB access.
    pub admin_access_level: i32,

    /// SES SMTP endpoint, e.g. `email-smtp.eu-west-1.amazonaws.com`. Empty
    /// disables email entirely (links are logged instead — see `mail`).
    pub smtp_host: String,
    /// `DASHBOARD_SMTP_HOST` is [`OFF`].
    pub email_off: bool,
    /// 587/25/2587 use STARTTLS; 465/2465 are TLS from the first byte. `mail`
    /// picks the right mode from this number.
    pub smtp_port: u16,
    /// Envelope sender. Must be an identity verified in SES, in production as
    /// well as in the sandbox.
    pub smtp_from: String,
    /// From `DASHBOARD_SMTP_USERNAME` — never the config file.
    pub smtp_username: String,
    /// From `DASHBOARD_SMTP_PASSWORD` — never the config file.
    pub smtp_password: String,

    /// From `DASHBOARD_TURNSTILE_SECRET` — never the config file. Empty
    /// disables the captcha entirely (see `turnstile`).
    pub turnstile_secret: String,
    /// `DASHBOARD_TURNSTILE_SECRET` is [`OFF`].
    pub captcha_off: bool,

    /// From `DASHBOARD_ALERT_WEBHOOK` — never the config file. Empty means no
    /// alerts (see `alerts`).
    pub alert_webhook: String,
}

impl DashboardConfig {
    pub fn load() -> Self {
        let p = PropertiesParser::load(DASHBOARD_CONFIG_FILE);

        // Any SMTP key left in the ini is now dead weight. For the credentials
        // it also means one may have been committed at some point; for the rest
        // it means someone is editing a file the server no longer reads, and
        // wondering why nothing changes.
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
            port: p.get_port("Port", 8080),
            public_base_url: p.get_string("PublicBaseUrl", "http://localhost:8080"),
            site_base_url: p.get_string("SiteBaseUrl", "https://battlecrab.com"),
            allowed_origins: p.get_string("AllowedOrigins", "battlecrab.com"),

            game_data_dir: p.get_string("GameDataDir", "dist/game"),

            // Key names match `Database.ini` (`URL`,
            // `MaximumDatabaseConnections`) so both servers are configured the
            // same way and the value can be copied across verbatim.
            database_url: p.get_string(
                "URL",
                "jdbc:sqlite:salvation.db?journal_mode=WAL&busy_timeout=5000",
            ),
            status_channel_address: p.get_string("StatusChannelAddress", "127.0.0.1:7778"),
            // Defaults match each server's `Monitor.ini` default port, so a
            // remote `Dashboard.ini` seeded before these keys existed still
            // polls the right places.
            monitor_targets: p.get_string(
                "MonitorTargets",
                "game_server=127.0.0.1:7779,login_server=127.0.0.1:7780",
            ),
            metrics_database: p.get_string("MetricsDatabase", "metrics.db"),
            metrics_poll_seconds: p.get_int("MetricsPollSeconds", 5).max(1).to_u64(),
            metrics_retention_days: p.get_int("MetricsRetentionDays", 7).max(1).to_u64(),
            log_search_enabled: p.get_bool("LogSearchEnabled", true),
            log_search_max_bytes: p
                .get_long("LogSearchMaxBytes", 256 * 1024 * 1024)
                .max(1)
                .to_u64(),
            log_search_timeout_ms: p.get_long("LogSearchTimeoutMs", 3000).max(1).to_u64(),
            log_search_concurrency: p.get_int("LogSearchConcurrency", 2).max(1).to_usize(),
            database_max_connections: p.get_int("MaximumDatabaseConnections", 5).max(1).to_u32(),

            // Deliberately NOT p.get_string: the value must never be readable
            // from the committed config file. See `SESSION_SECRET_ENV`.
            session_secret: std::env::var(SESSION_SECRET_ENV).unwrap_or_else(|_| {
                if cfg!(debug_assertions) {
                    tracing::warn!(
                        "${SESSION_SECRET_ENV} not set — using the fixed debug-build \
                         fallback key. Fine for local dev; release builds refuse to boot."
                    );
                    DEBUG_FALLBACK_SESSION_SECRET.to_string()
                } else {
                    // Left empty so validate_session_secret() fails the boot
                    // with its full explanation.
                    String::new()
                }
            }),
            session_ttl_days: p.get_long("SessionTtlDays", 7),

            registration_enabled: p.get_bool("RegistrationEnabled", true),
            min_password_length: or_no_limit(p.get_int("MinPasswordLength", 8)),
            // The client's login box caps out well before the column does.
            max_password_length: or_no_limit(p.get_int("MaxPasswordLength", 45)),
            max_login_length: or_no_limit(p.get_int("MaxLoginLength", 45)),
            // `.max(1)`: zero would make the feature unreachable while looking
            // like a configured value rather than a mistake.
            max_game_accounts: p.get_int("MaxGameAccounts", 5).max(1).to_usize(),

            login_rate_limit: u32::try_from(p.get_int("LoginRateLimit", 10)).unwrap_or(u32::MAX),
            login_rate_window_secs: u64::try_from(p.get_long("LoginRateWindowSecs", 300))
                .unwrap_or(u64::MAX),

            // `.max(1)`: zero or negative would make every ordinary account an
            // admin, which is the one direction this knob must never fail in.
            admin_access_level: p.get_int("AdminAccessLevel", 100).max(1),

            // SMTP is environment-only, all of it — see SMTP_HOST_ENV.
            smtp_host,
            email_off,
            // A malformed port is not silently coerced to the default: that
            // would turn a typo into a connection failure against the wrong
            // port, diagnosed nowhere.
            smtp_port: match std::env::var(SMTP_PORT_ENV) {
                Ok(v) if !v.trim().is_empty() => parse_port(SMTP_PORT_ENV, v.trim())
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

            // Environment-only, like the session secret. Empty = disabled.
            turnstile_secret,
            captcha_off,
            alert_webhook: std::env::var(ALERT_WEBHOOK_ENV).unwrap_or_default(),
        }
    }

    /// How long a password may be.
    #[must_use]
    pub fn password_length(&self) -> RangeInclusive<usize> {
        self.min_password_length..=self.max_password_length
    }

    /// The variables without which no email can be sent, of those that are empty.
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

/// A length from the config. Below zero is no limit: as a maximum it lets every
/// length in, and as a minimum none, so a typo cannot allow empty passwords.
fn or_no_limit(length: i32) -> usize {
    usize::try_from(length).unwrap_or(usize::MAX)
}

/// Why a session secret is unusable, if it is.
///
/// Checked at startup and fatal: booting with a weak or absent signing key
/// would mean forgeable session cookies and forgeable password-reset links.
///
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
        // Long enough in bytes but not in characters: `len()` would let it pass.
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
        // The message has to say how to produce one, not just that it is wrong.
        assert!(err.contains("openssl rand -hex 32"));
    }

    #[test]
    fn the_debug_fallback_passes_validation() {
        // If this ever fails, debug builds would boot straight into the FATAL
        // path the fallback exists to avoid.
        assert!(validate_session_secret(DEBUG_FALLBACK_SESSION_SECRET).is_ok());
    }

    /// The shipped ini must define no SMTP key at all.
    ///
    /// This is the actual regression: the deploy script rewrote these keys with
    /// `sed "s|^SmtpHost.*|...|"`, which changes nothing and still exits 0 when
    /// the key is absent from the remote copy — so mail stayed disabled while
    /// the deploy reported success. Re-adding a key here would revive that
    /// whole failure mode, and would look like it works locally.
    #[test]
    fn the_shipped_ini_defines_no_smtp_keys() {
        let ini = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/Dashboard.ini"
        ))
        .expect("dist/game/config/Dashboard.ini should be readable");

        for line in ini.lines() {
            let line = line.trim();
            // Comments are where these keys are *documented*, which is fine.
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
