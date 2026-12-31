use commons::config::IniSection;
use std::net::SocketAddr;
use std::sync::Arc;

use dashboard_api::config::DashboardConfig;
use dashboard_api::state::App;

#[tokio::main]
async fn main() {
    // The `process::exit` paths below bypass this guard, so their last lines
    // may miss the log file.
    let _log_guard = commons::logging::init("dist/game/", "dashboard_api");
    commons::logging::install_panic_hook();

    // Its own audit directory: sharing the game server's would interleave
    // appends, and each retention sweep would delete the other's files.
    let mut audit_config = commons::audit::AuditConfig::load_from("dist/game/");
    audit_config.directory = dashboard_api::logsearch::DASHBOARD_AUDIT_DIR.to_string();
    let _audit_guard = commons::audit::init("dist/game/", &audit_config);

    let config = DashboardConfig::load();

    if let Err(reason) = dashboard_api::config::validate_session_secret(&config.session_secret) {
        eprintln!("FATAL: {reason}");
        std::process::exit(1);
    }

    // `commons::db::init` creates a missing file, so a wrong path gives an
    // empty database: resolve it the same way (against the executable's
    // directory) and check it first.
    let absolute = dashboard_api::db::sqlite_path(&config.database_url).map(|p| {
        if p.is_absolute() {
            p
        } else {
            commons::db::executable_dir().join(p)
        }
    });

    if let Some(path) = &absolute {
        tracing::info!("opening database {}", path.display());
    } else {
        tracing::info!(
            "opening database {}",
            commons::db::redact(&config.database_url)
        );
    }

    if let Some(shown) = &absolute
        && !shown.exists()
    {
        eprintln!(
            "FATAL: database file does not exist:\n  {}\n\n\
                 dashboard_api will not create one — it must open the SAME SQLite file the \
                 login and game servers use.\n\
                 A relative path resolves against the executable's directory (target/debug \
                 under `cargo run`), not the working directory — set an absolute path via \
                 DIST_GAME_CONFIG_DASHBOARD_URL, e.g.\n  \
                 DIST_GAME_CONFIG_DASHBOARD_URL='jdbc:sqlite:/path/to/salvation.db?\
                 journal_mode=WAL&busy_timeout=5000'",
            shown.display(),
        );
        std::process::exit(1);
    }

    let db = match commons::db::connect(&config.database_url, config.database_max_connections).await
    {
        Ok(db) => db,
        Err(e) => {
            eprintln!("FATAL: cannot open database: {e}");
            std::process::exit(1);
        }
    };

    // The file may exist but be an empty database, so the tables are checked
    // too.
    match commons::db::missing_tables(&db, &dashboard_api::db::REQUIRED_TABLES).await {
        Ok(missing) if !missing.is_empty() => {
            eprintln!(
                "FATAL: database is missing required table(s): {}\n  {}\n\n\
                 This is not the game database. The usual cause is an empty file created by a \
                 previous run with a wrong path or working directory.\n\
                 Point DIST_GAME_CONFIG_DASHBOARD_URL at the real salvation.db (the same \
                 one dist/login/config/Database.ini uses), and delete the empty file.",
                missing.join(", "),
                absolute.as_ref().map_or_else(
                    || commons::db::redact(&config.database_url),
                    |p| p.display().to_string()
                ),
            );
            std::process::exit(1);
        }
        Ok(_) => {}
        Err(e) => {
            eprintln!("FATAL: cannot inspect database schema: {e}");
            std::process::exit(1);
        }
    }

    let addr: SocketAddr = format!("{}:{}", config.bind_address, config.port)
        .parse()
        .expect("BindAddress/Port must form a valid socket address");

    if !config.public_base_url.starts_with("https://") {
        tracing::warn!(
            "PublicBaseUrl is not https — session cookies will not be marked Secure. \
             Do not run this way in production."
        );
    }

    let monitor = dashboard_api::monitor::start(&config).await;
    let state = Arc::new(App::new(db, config).with_monitor(monitor));

    if !cfg!(debug_assertions)
        && let Err(reason) = state.check_services()
    {
        eprintln!("FATAL: {reason}");
        std::process::exit(1);
    }

    if !state.mailer.is_enabled() {
        tracing::warn!(
            "email is DISABLED — unset, empty or off: {}. Password-reset and verification links \
             will be written to this log instead of being sent. Every SMTP setting comes from \
             the environment (systemd EnvironmentFile), never from Dashboard.ini.",
            state.config.missing_smtp_vars().join(", "),
        );
    }

    if !state.turnstile.is_enabled() {
        tracing::warn!(
            "captcha is DISABLED — ${} is unset, empty or off. Registration, password-reset \
             and throttled logins will not require a Turnstile check. Fine for local \
             dev; production sets it in the systemd EnvironmentFile.",
            dashboard_api::config::TURNSTILE_SECRET_ENV,
        );
    }

    let app = dashboard_api::app(state);

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("FATAL: cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };
    tracing::info!("dashboard listening on http://{addr}");

    if let Err(e) = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    {
        tracing::error!("server error: {e}");
        std::process::exit(1);
    }
}
