use commons::config::IniSection;
use std::sync::Arc;

use commons::tls::ServerKey;
use loginserver::config::{LOGIN_ROOT, LoginConfig};
use loginserver::context::LoginContext;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(fingerprint) = commons::tls::key_command(&args) {
        println!("{}", fingerprint?);
        return Ok(());
    }

    // Held for the whole of `main`: dropping the guard stops the writer threads
    // and truncates the tail of the log.
    let _log_guard = commons::logging::init(LOGIN_ROOT, "login_server");
    commons::logging::install_panic_hook();

    let _audit_guard = commons::audit::init(
        LOGIN_ROOT,
        &commons::audit::AuditConfig::load_from(LOGIN_ROOT),
    );

    loginserver::metrics::register_metrics();
    commons::monitor::spawn(
        "login_server",
        &commons::monitor::MonitorConfig::load(LOGIN_ROOT, 7780),
        None,
        commons::logsearch::Source::of_server("login_server", LOGIN_ROOT),
    )
    .await;
    commons::monitor::clients::set_provider(
        || commons::monitor::clients::ready(loginserver::clients::records()),
        |id, connected_ms| {
            commons::monitor::clients::ready(loginserver::clients::kick(id, connected_ms))
        },
    );

    let config = LoginConfig::load();

    // First, so that a server without a key stops before it touches anything.
    let tls_key = ServerKey::load(&config.tls_key_file)
        .inspect_err(|e| tracing::error!("LoginServer: {e}"))?;
    info!("LoginServer: TLS key {}", tls_key.fingerprint());

    let db = commons::db::connect(&config.database_url, config.database_max_connections).await?;

    let gs_table = loginserver::gs_table::GameServerTable::load(&db).await;

    info!("Loading LoginController...");
    let controller = loginserver::controller::spawn(
        loginserver::controller::ControllerSettings {
            auto_create_accounts: config.auto_create_accounts,
            login_try_before_ban: config.login_try_before_ban,
            login_block_after_ban_ms: i64::from(config.login_block_after_ban) * 1000,
            show_licence: config.show_licence,
            accept_new_gameserver: config.accept_new_gameserver,
        },
        db.clone(),
        gs_table,
    );
    let bind = format!("{}:{}", config.login_bind_address, config.port_login);
    let gs_port = config.game_server_login_port;
    let gs_host =
        loginserver::gs_link::listener::bind_host(&config.game_server_login_host, gs_port)?
            .to_string();
    let ctx = Arc::new(LoginContext::new(
        config,
        db,
        controller.clone(),
        tls_key.acceptor(),
    ));

    let gs_listener = tokio::net::TcpListener::bind((gs_host.as_str(), gs_port)).await?;
    info!("Listening for GameServers on {gs_host}:{gs_port}");

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    info!("LoginServer: is now listening on: {bind}");
    loginserver::serve(ctx.clone(), listener, gs_listener);

    loginserver::status_channel::spawn(ctx.clone()).await;

    if ctx.config.backup_database {
        tokio::spawn(loginserver::backup::schedule(ctx.clone()));
    }

    // Exit code 2 asks the wrapper for a restart.
    let restart = async {
        // A time below zero never comes.
        let hours = u64::try_from(ctx.config.login_server_schedule_restart_time);
        if ctx.config.login_server_schedule_restart
            && let Ok(hours) = hours
        {
            info!("Scheduled LS restart after {hours} hours.");
            tokio::time::sleep(std::time::Duration::from_secs(hours * 3600)).await;
            true
        } else {
            std::future::pending().await
        }
    };

    let restart_requested = tokio::select! {
        () = commons::shutdown::wait_for_signal() => false,
        r = restart => r,
    };

    info!("LoginServer: shutting down.");
    if ctx.config.backup_database {
        loginserver::backup::run(&ctx.config).await;
    }
    let _ = ctx.db.clone().close().await;
    if restart_requested {
        std::process::exit(2);
    }
    Ok(())
}
