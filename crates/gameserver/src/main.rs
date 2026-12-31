use commons::config::IniSection;
use std::sync::Arc;
use std::time::{Duration, Instant};

use data::GameData;
use data::config::Config;
use db::DbCommand;
use gameserver::game_loop::channel::{GameEvent, MonitorRequest};
use gameserver::game_loop::{self, GameThreadChannels, Shutdown, watchdog};
use network::connection::{self, NetworkConfig};
use network::loginlink::{self, LoginLinkConfig};
use tokio::net::TcpListener;
use tracing::{info, warn};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[expect(
    clippy::unnecessary_wraps,
    reason = "the monitor takes a probe that may have no answer"
)]
fn heap_bytes() -> Option<u64> {
    let mut current_commit: usize = 0;
    // SAFETY: mimalloc checks every out-pointer for NULL and writes only
    // through the non-NULL one, which points at a live local.
    unsafe {
        libmimalloc_sys::mi_process_info(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut current_commit,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
    Some(current_commit as u64)
}

const HANG_FLUSH_TIMEOUT: Duration = Duration::from_secs(60);

#[tokio::main]
async fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    // The process does not chdir into the datapack, so other relative paths,
    // such as the SQLite URL, resolve against the start directory.
    let (datapack_root, root_source) = resolve_datapack_root();

    // Held for the whole of `main`: dropping it stops the log writers and cuts
    // off the tail of the log.
    let log_guard = commons::logging::init(&datapack_root, "game_server");
    commons::logging::install_panic_hook();
    root_source.report(&datapack_root);

    // Keep the guard to the end of `main` so queued audit records are written.
    let audit_guard = commons::audit::init(
        &datapack_root,
        &commons::audit::AuditConfig::load_from(&datapack_root),
    );

    game_loop::register_metrics();
    commons::monitor::spawn(
        "game_server",
        &commons::monitor::MonitorConfig::load(&datapack_root, 7779),
        Some(heap_bytes),
        commons::logsearch::Source::of_server("game_server", &datapack_root),
    )
    .await;

    let server_load_start = Instant::now();

    let mut config = Config::load_from(&datapack_root);
    let tls_key = commons::tls::ServerKey::load(config.server.tls_key_file.as_ref())
        .inspect_err(|e| tracing::error!("GameServer: {e}"))?;
    info!("GameServer: TLS key {}", tls_key.fingerprint());

    print_section("Data");
    let mut data = GameData::load_from_with(
        &datapack_root,
        data::DataOptions {
            maximum_player_level: config.character.maximum_player_level,
            correct_prices: config.general.correct_prices,
            custom_npc_data: config.general.custom_npc_data,
            custom_skills_load: config.general.custom_skills_load,
            custom_items_load: config.general.custom_items_load,
            custom_multisell_load: config.general.custom_multisell_load,
            custom_buylist_load: config.general.custom_buylist_load,
            fake_players_enabled: config.custom_misc.fake_players_enabled,
        },
    );
    data.combat_caps = data::CombatCaps {
        run_spd_boost: config.character.run_spd_boost,
        max_run_speed_summon: config.character.max_run_speed_summon,
        max_hp: config.character.max_hp,
        max_p_atk: config.character.max_p_atk,
        max_m_atk: config.character.max_m_atk,
        max_p_crit_rate: config.character.max_p_crit_rate,
        max_m_crit_rate: config.character.max_m_crit_rate,
        max_p_skill_crit_rate: config.character.max_p_skill_crit_rate,
        max_p_atk_speed: config.character.max_p_atk_speed,
        max_m_atk_speed: config.character.max_m_atk_speed,
        max_evasion: config.character.max_evasion,
        max_run_speed: config.character.max_run_speed,
        max_buff_count: config.character.max_buff_count,
        max_dance_count: config.character.max_dance_count,
        max_triggered_buff_count: config.character.triggered_buffs_max_amount,
    };
    data.gm = data::GmSettings {
        hero_aura: config.general.gm_hero_aura,
        startup_builder_hide: config.general.gm_startup_builder_hide,
        startup_invulnerable: config.general.gm_startup_invulnerable,
        startup_invisible: config.general.gm_startup_invisible,
        startup_silence: config.general.gm_startup_silence,
        startup_auto_list: config.general.gm_startup_auto_list,
        startup_diet_mode: config.general.gm_startup_diet_mode,
        give_special_skills: config.general.gm_give_special_skills,
        give_special_aura_skills: config.general.gm_give_special_aura_skills,
    };
    data.skill_check = data::SkillCheckSettings {
        enable: config.general.skill_check_enable,
        remove: config.general.skill_check_remove,
        gm: config.general.skill_check_gm,
    };
    data.default_access_level = config.general.default_access_level;
    // Must be set before any html is read.
    data::htm_cache::set_html_settings(data::htm_cache::HtmlSettings {
        check_encoding: config.general.check_html_encoding,
    });
    let html = data::htm_cache::install_cache(&datapack_root, config.general.htm_cache);
    if config.general.htm_cache {
        info!(
            "Cache[HTML]: {:.3} megabytes on {} files loaded.",
            html.megabytes(),
            html.files
        );
    } else {
        info!("Cache[HTML]: Running lazy cache.");
    }
    data.skill_data
        .apply_skill_duration_list(&config.character.skill_duration_list);

    print_section("Geodata");
    let mut geo_engine = geo::GeoEngine::load(std::path::Path::new(&config.geoengine.geodata_path));
    if geo_engine.loaded_tiles().is_empty() && config.geoengine.path_finding > 0 {
        config.geoengine.path_finding = 0;
        info!("GeoEngine: Pathfinding is disabled.");
    }
    geo_engine.path_finding = config.geoengine.path_finding > 0;
    geo_engine.avoid_obstructed_path_nodes = config.geoengine.avoid_obstructed_path_nodes;
    // Doors must be registered before the geodata engine is shared with the
    // path worker.
    for t in &data.door_data.doors {
        gameserver::game_loop::npc::register_door_collision(&mut geo_engine, t);
    }
    let geo = Arc::new(geo_engine);

    let (events_tx, events_rx) = std::sync::mpsc::channel::<GameEvent>();
    let net_tx = gameserver::game_loop::channel::net_event_tx(events_tx.clone());
    let login_tx = gameserver::game_loop::channel::login_event_tx(events_tx.clone());
    let db_event_tx = gameserver::game_loop::channel::db_event_tx(events_tx.clone());
    let (list_tx, kick_tx) = (events_tx.clone(), events_tx.clone());
    commons::monitor::clients::set_provider(
        move || {
            let (tx, rx) = tokio::sync::oneshot::channel();
            list_tx
                .send(GameEvent::Monitor(MonitorRequest::Clients(tx)))
                .ok()?;
            Some(rx)
        },
        move |id, connected_ms| {
            let (reply, rx) = tokio::sync::oneshot::channel();
            kick_tx
                .send(GameEvent::Monitor(MonitorRequest::Kick {
                    id,
                    connected_ms,
                    reply,
                }))
                .ok()?;
            Some(rx)
        },
    );
    let path_event_tx = gameserver::game_loop::channel::path_event_tx(events_tx);
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_cmd_rx) = tokio::sync::mpsc::unbounded_channel::<DbCommand>();
    let (path_tx, path_req_rx) = std::sync::mpsc::channel();
    // Released once boot data is loaded, so the login server cannot route
    // players to a half-loaded world.
    let (login_ready_tx, login_ready_rx) = tokio::sync::oneshot::channel::<()>();

    let path_thread = geo::worker::spawn(
        geo.clone(),
        config.geoengine.path.clone(),
        path_req_rx,
        path_event_tx,
    );

    print_section("Database");
    let db_thread = db::spawn(
        config.server.database_url.clone(),
        config.server.database_max_connections,
        config.server.max_characters_number_per_account,
        db::IdManagerBoot {
            clean_up: config.general.database_clean_up,
            first_object_id: config.general.first_object_id.into(),
            last_object_id: config.general.last_object_id.into(),
        },
        db::GroundItemBootConfig {
            save_dropped_item: config.general.save_dropped_item,
            clear_dropped_item_table: config.general.clear_dropped_item_table,
            empty_dropped_item_table_after_load: config.general.empty_dropped_item_table_after_load,
        },
        db_cmd_rx,
        db_event_tx,
    );

    print_section("ThreadPool");
    info!(
        "ThreadPool: game thread + DB thread + tokio runtime (config sizes scheduled={}, instant={} kept for parity).",
        config.server.scheduled_thread_pool_size, config.server.instant_thread_pool_size
    );

    let shutdown = Shutdown::new();
    let heartbeat = watchdog::Heartbeat::default();
    let game_thread = game_loop::spawn(
        shutdown.clone(),
        GameThreadChannels {
            events_rx,
            link_tx: link_tx.clone(),
            login_ready_tx,
            db_tx: db_tx.clone(),
            data,
            geo,
            path_tx,
            path_finding: config.geoengine.path_finding,
            path_cfg: config.geoengine.path.clone(),
            geoedit_path: config.geoengine.geoedit_path.clone(),
            max_characters_per_account: config.server.max_characters_number_per_account,
            security: config.security.clone(),
            delete_days: config.character.delete_days,
            starting_adena: config.character.starting_adena,
            cfg: config.combat(),
            install_scripts: gameserver::scripts::install,
            heartbeat: heartbeat.clone(),
        },
    );

    let link_cfg = LoginLinkConfig {
        host: config.server.game_server_login_host.clone(),
        port: config.server.game_server_login_port,
        game_port: config.server.port_game,
        hex_id: config.hex_id.clone(),
        hexid_path: Some(config.hexid_path.clone()),
        request_id: config.server_id,
        accept_alternate: config.server.accept_alternate_id,
        reserve_host: config.reserve_host_on_login,
        max_players: config.server.maximum_online_users,
        hosts: config.ip_config.pairs(),
        server_list_type: config.server.server_list_type,
        server_list_bracket: config.server.server_list_bracket,
        server_list_age: config.server.server_list_age,
        gmonly: config.server_gmonly,
    };
    tokio::spawn(loginlink::run(link_cfg, link_rx, login_tx, login_ready_rx));

    let net_cfg = Arc::new(NetworkConfig {
        tls: tls_key.acceptor(),
        protocol_list: config.server.protocol_list.clone(),
        server_id: config.server_id,
        is_classic: (config.server.server_list_type & 0x400) == 0x400,
        security: config.security.clone(),
        drop_packets: config.network.drop_packets,
        drop_packet_threshold: config.network.drop_packet_threshold,
    });
    let bind = format!(
        "{}:{}",
        config.server.gameserver_hostname, config.server.port_game
    );
    let listener = TcpListener::bind(&bind).await?;
    let ban_db = match commons::db::connect(&config.server.database_url, 2).await {
        Ok(db) => Some(db),
        Err(e) => {
            warn!("GameServer: IP bans will not be checked on connect — {e}");
            None
        }
    };
    tokio::spawn(connection::accept_loop(listener, net_tx, net_cfg, ban_db));

    info!(
        "GameServer: started in {} seconds. Listening on {bind}. Max online users: {}.",
        server_load_start.elapsed().as_secs(),
        config.server.maximum_online_users
    );

    // Exit nonzero if the game thread dies without a shutdown request, so
    // systemd restarts the server instead of leaving a listener on a dead game
    // loop.
    let mut game_join = tokio::task::spawn_blocking(move || game_thread.join());
    let game_result = tokio::select! {
        () = commons::shutdown::wait_for_signal() => {
            info!("GameServer: shutting down.");
            shutdown.request();
            game_join.await?
        }
        res = &mut game_join => res?,
        doing = heartbeat.stalled(watchdog::STALL_SECS, Duration::from_secs(1)) => {
            tracing::error!(
                "GameServer: the game loop hangs in {doing}; flushing DB and exiting for restart."
            );
            // A hung game thread cannot be joined, but what is already queued
            // for the database can still be written.
            let _ = db_tx.send(DbCommand::Shutdown);
            let flushed = tokio::task::spawn_blocking(move || db_thread.join());
            if tokio::time::timeout(HANG_FLUSH_TIMEOUT, flushed).await.is_err() {
                tracing::error!("GameServer: the DB flush did not finish either.");
            }
            // Dropped by hand: `exit` runs no destructors and these guards
            // write the tail of the logs.
            drop(audit_guard);
            drop(log_guard);
            std::process::exit(1);
        }
    };
    let crashed = game_result.is_err() || !shutdown.is_requested();
    if crashed {
        warn!(
            "GameServer: game thread terminated unexpectedly; flushing DB and exiting for restart."
        );
    }
    // The path worker unblocks once the game thread's World is gone; only then
    // flush and stop the DB thread.
    tokio::task::spawn_blocking(move || path_thread.join())
        .await?
        .ok();
    let _ = db_tx.send(DbCommand::Shutdown);
    tokio::task::spawn_blocking(move || db_thread.join())
        .await?
        .ok();
    if crashed {
        return Err(
            "game thread terminated unexpectedly (panic); exiting nonzero for restart".into(),
        );
    }
    // Exit code 2 after a restart countdown (the start script loops on it), 0
    // otherwise.
    let code = shutdown.exit_code();
    info!("GameServer: shutdown complete (exit status {code}).");
    Ok(std::process::ExitCode::from(code))
}

/// How the datapack root was found; returned rather than logged because the
/// resolver runs before logging is set up.
enum RootSource {
    Env,
    Deployed,
    Dev,
    NotFound,
}

impl RootSource {
    fn report(&self, root: &str) {
        match self {
            Self::Env => info!("GameServer: datapack root from DATAPACK_ROOT: {root}"),
            Self::Deployed => {}
            Self::Dev => info!("GameServer: datapack root: dist/game"),
            Self::NotFound => warn!(
                "GameServer: could not locate {}; using the working directory.",
                data::config::server::SERVER_CONFIG_FILE
            ),
        }
    }
}

fn resolve_datapack_root() -> (String, RootSource) {
    const CONFIG: &str = data::config::server::SERVER_CONFIG_FILE;

    if let Ok(root) = std::env::var("DATAPACK_ROOT") {
        let root = if root.ends_with('/') {
            root
        } else {
            format!("{root}/")
        };
        return (root, RootSource::Env);
    }
    if std::path::Path::new(CONFIG).exists() {
        return (String::new(), RootSource::Deployed);
    }
    if std::path::Path::new("dist/game").join(CONFIG).exists() {
        return ("dist/game/".to_string(), RootSource::Dev);
    }
    (String::new(), RootSource::NotFound)
}

fn print_section(section: &str) {
    let mut s = format!("=[ {section} ]");
    while s.len() < 61 {
        s.insert(0, '-');
    }
    info!("{s}");
}
