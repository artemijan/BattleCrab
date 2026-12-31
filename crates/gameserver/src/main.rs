//! Port of `org.l2jmobius.gameserver.GameServer` — bootstrap in the same order
//! (GUI dropped by decision #10; ThreadPool replaced by the game thread + tokio
//! runtime per THREADING_MODEL): logging and the monitor, config, the
//! datapack, geodata and its pathfinding worker, the DB thread, the game
//! thread (handed `scripts::install`), the login link and the client listener;
//! then it waits for shutdown and joins the threads in turn.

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

/// The game thread is a single thread that allocates constantly — a `Vec` per
/// packet built, per broadcast recipient, per per-tick scratch list — and it is
/// the one thread whose latency the whole server's tick budget rides on. The
/// system allocator is not tuned for that shape; mimalloc's thread-local free
/// lists are.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The monitor sampler's heap reading (`docs/MONITORING.md` §4): mimalloc's
/// committed memory. Precise on Windows, and on Linux/macOS the read/write
/// memory mimalloc has reserved — which is the number that tracks a leak or a
/// burst, as opposed to RSS, which also counts code, stacks and the mmapped
/// geodata.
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
            &mut current_commit,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
    Some(current_commit as u64)
}

/// How long the database gets to write what is queued when the game loop hangs.
const HANG_FLUSH_TIMEOUT: Duration = Duration::from_secs(60);

#[tokio::main]
async fn main() -> Result<std::process::ExitCode, Box<dyn std::error::Error>> {
    // Where the datapack lives, as a path *prefix*. The process deliberately
    // does NOT chdir into it: everything datapack-relative is addressed through
    // this root, so anything that is not part of the datapack — above all the
    // SQLite `URL`, which must name the same file as the login server's —
    // resolves against the directory the server was actually started in.
    //
    // Resolved before logging is set up, because `Logging.ini` lives in the
    // datapack too — hence the deferred `root_source` rather than logging from
    // inside the resolver.
    let (datapack_root, root_source) = resolve_datapack_root();

    // Held for the whole of `main`: dropping it stops the writer threads and
    // truncates the tail of the log.
    let log_guard = commons::logging::init(&datapack_root, "game_server");
    commons::logging::install_panic_hook();
    root_source.report(&datapack_root);

    // Audit records travel their own never-dropped sink; the guard joins the
    // writer on shutdown so nothing queued is lost. Started after logging so
    // that any complaint from it is visible.
    let audit_guard = commons::audit::init(
        &datapack_root,
        &commons::audit::AuditConfig::load(&datapack_root),
    );

    // "How is the server doing" is a counter question, not a log question —
    // the sampler below charts these on the dashboard.
    game_loop::register_metrics();
    // The 5 s sampler + channel the dashboard polls (Monitor.ini), which also
    // searches this server's logs for it. Started right after registration so
    // its baseline predates any traffic.
    commons::monitor::spawn(
        "game_server",
        &commons::monitor::MonitorConfig::load(&datapack_root, 7779),
        Some(heap_bytes),
        commons::logsearch::Source::of_server("game_server", &datapack_root),
    )
    .await;

    let server_load_start = Instant::now();

    // Java: Config.load(ServerMode.GAME).
    let mut config = Config::load_from(&datapack_root);
    // Before anything is loaded: a server without its key is of no use.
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
    // Stat ceilings + run-speed boost live in Player.ini; fold them into the
    // read-only data bundle the stat finalizers read (`GameData::combat_caps`).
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
    // GM login-state / hero-aura settings live in General.ini; fold them into
    // the same data bundle the enter-world flow and UserInfo read.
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
    // `HtmCache.loadFile`'s content-affecting key, installed before any
    // html is read.
    data::htm_cache::set_html_settings(data::htm_cache::HtmlSettings {
        check_encoding: config.general.check_html_encoding,
    });
    // `HtmCache.getInstance()`: on `HtmCache = True` every html file is loaded
    // now, so no dialog open ever reads the disk on the game thread.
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
    // Player.ini `EnableModifySkillDuration`/`SkillDurationList`: bake the
    // per-skill `abnormalTime` overrides into the loaded skills (Java does this
    // in the `Skill` constructor). No-op when the list is empty/disabled.
    data.skill_data
        .apply_skill_duration_list(&config.character.skill_duration_list);

    // Java: print_section("Geodata") → GeoEngine.getInstance() (scans
    // GeoDataPath for `{x}_{y}.l2j` regions; missing files just stay null).
    print_section("Geodata");
    let mut geo_engine = geo::GeoEngine::load(std::path::Path::new(&config.geoengine.geodata_path));
    // "Avoid wrong configuration when no files are loaded."
    if geo_engine.loaded_tiles().is_empty() && config.geoengine.path_finding > 0 {
        config.geoengine.path_finding = 0;
        info!("GeoEngine: Pathfinding is disabled.");
    }
    geo_engine.path_finding = config.geoengine.path_finding > 0;
    geo_engine.avoid_obstructed_path_nodes = config.geoengine.avoid_obstructed_path_nodes;
    // Door collision polygons register before the engine is shared — the
    // path worker sees closed doors through the same queries (Java
    // `checkIfDoorsBetween` inside canSeeTarget/canMoveToTarget). The door
    // *entities* spawn on the game thread (`game_loop::npc::doors::spawn_doors`).
    for t in &data.door_data.doors {
        geo_engine.doors.register(
            t.id,
            t.node_x,
            t.node_y,
            t.z_min(),
            t.z_max(),
            t.open_by_default,
        );
        if !t.check_collision {
            geo_engine.doors.ignore_collision(t.id);
        }
    }
    let geo = Arc::new(geo_engine);

    // The unified service→game channel (network, login-link, DB, path — each
    // service gets its own typed facade over the same sender), plus the
    // per-service command channels the game thread sends *to* them on.
    let (events_tx, events_rx) = std::sync::mpsc::channel::<GameEvent>();
    let net_tx = gameserver::game_loop::channel::net_event_tx(events_tx.clone());
    let login_tx = gameserver::game_loop::channel::login_event_tx(events_tx.clone());
    let db_event_tx = gameserver::game_loop::channel::db_event_tx(events_tx.clone());
    // The Audit page's live client list (`docs/MONITORING.md` §10): the
    // monitor channel asks the game thread, which owns the sessions.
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
    // Released by the game thread once all boot data (incl. clans) is loaded,
    // gating the login-link connect so the login server can't route players to
    // a half-populated world (Java: `LoginServerThread.start()` after all data).
    let (login_ready_tx, login_ready_rx) = tokio::sync::oneshot::channel::<()>();

    // Path-worker thread (Java: CellPathFinding, run synchronously there —
    // here the game thread talks to it through the channels above). Shares
    // the read-only geodata; exits when the game thread drops its sender.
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

    // The game thread owns World; it runs until shutdown is requested.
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

    // Login-link (Java: LoginServerThread.start()).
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
        // Subnet→host pairs from ipconfig.xml (or auto-detected), so the login
        // server hands each client the game address for its own network.
        hosts: config.ip_config.pairs(),
        server_list_type: config.server.server_list_type,
        server_list_bracket: config.server.server_list_bracket,
        server_list_age: config.server.server_list_age,
        gmonly: config.server_gmonly,
    };
    tokio::spawn(loginlink::run(link_cfg, link_rx, login_tx, login_ready_rx));

    // Client connection handler (Java: ConnectionBuilder(...).build().start()).
    let net_cfg = Arc::new(NetworkConfig {
        tls: tls_key.acceptor(),
        packet_encryption: config.server.packet_encryption,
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
    // Its own small pool: the acceptor reads `ip_bans` per connection, off the
    // DB thread, which owns the game's writes.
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

    // Java: JVM shutdown hook -> Shutdown. Also handles SIGTERM (systemd's
    // default stop signal), not just SIGINT — see commons::shutdown.
    // Also watch the game thread itself: if it dies without a shutdown request
    // (a panic that escaped the per-packet guard), the process must exit
    // nonzero so systemd's Restart=on-failure brings the server back instead
    // of leaving a listener attached to a dead game loop.
    let mut game_join = tokio::task::spawn_blocking(move || game_thread.join());
    let game_result = tokio::select! {
        _ = commons::shutdown::wait_for_signal() => {
            info!("GameServer: shutting down.");
            shutdown.request();
            // Join the game thread so its final tick (drain + save) completes.
            game_join.await?
        }
        res = &mut game_join => res?,
        doing = heartbeat.stalled(watchdog::STALL_SECS, Duration::from_secs(1)) => {
            tracing::error!(
                "GameServer: the game loop hangs in {doing}; flushing DB and exiting for restart."
            );
            // Neither the game thread nor, through it, the path worker can be
            // joined. What is already queued for the database still can be
            // written.
            let _ = db_tx.send(DbCommand::Shutdown);
            let flushed = tokio::task::spawn_blocking(move || db_thread.join());
            if tokio::time::timeout(HANG_FLUSH_TIMEOUT, flushed).await.is_err() {
                tracing::error!("GameServer: the DB flush did not finish either.");
            }
            // Returning would wait for the hanging thread's `spawn_blocking`.
            // Dropped by hand, because `exit` runs no destructors and these
            // guards write the tail of the logs.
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
    // The game thread's World held the last path-request sender, so the path
    // worker is already unblocking; then flush and stop the DB thread.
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
    // Java's exit status: 2 after a restart countdown (`startServer.sh`
    // loops on it), 0 otherwise.
    let code = shutdown.exit_code();
    info!("GameServer: shutdown complete (exit status {code}).");
    Ok(std::process::ExitCode::from(code))
}

/// Locates the datapack and returns it as a path **prefix** (empty, or ending
/// in `/`) to be joined onto datapack-relative paths.
///
/// Explicitly does not change the working directory. The server used to chdir
/// into `dist/game`, which made every relative path in every ini resolve
/// against the datapack — including `URL`, the SQLite file shared with the
/// login server. That is the wrong default for exactly that one setting: the
/// two servers then need *different* URL strings to name the *same* file, and
/// making them match silently points the game server at its own empty database
/// (SQLite creates rather than fails), which surfaces as "no such table".
///
/// `DATAPACK_ROOT` overrides the search for deployments that keep the datapack
/// somewhere other than beside the binary.
/// How the datapack root was found. The resolver runs before the logging
/// subscriber exists — `Logging.ini` is itself datapack-relative — so it
/// returns where the root came from instead of logging it, and `main` reports
/// it through [`RootSource::report`] once there is somewhere for it to go.
enum RootSource {
    /// Taken from the `DATAPACK_ROOT` override.
    Env,
    /// Launched from inside the datapack (the deployed layout).
    Deployed,
    /// Launched from the repo root (the development layout).
    Dev,
    /// Nothing found; falling back to the working directory.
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
    // Launched from inside the datapack (the deployed layout).
    if std::path::Path::new(CONFIG).exists() {
        return (String::new(), RootSource::Deployed);
    }
    // Launched from the repo root (the development layout).
    if std::path::Path::new("dist/game").join(CONFIG).exists() {
        return ("dist/game/".to_string(), RootSource::Dev);
    }
    // Fall through with an empty root so the config loader reports the missing
    // file against the working directory, which is where the user expects it.
    (String::new(), RootSource::NotFound)
}

fn print_section(section: &str) {
    let mut s = format!("=[ {section} ]");
    while s.len() < 61 {
        s.insert(0, '-');
    }
    info!("{s}");
}
