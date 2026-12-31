//! The game thread owns the `World`; `game_loop` may use the lower crates and
//! never names `crate::scripts`.

pub(crate) mod activities;
pub(crate) mod admin;
pub(crate) mod automation;
#[cfg(feature = "bench-api")]
pub mod bench_api;
mod boot;
pub mod channel;
pub(crate) mod character;
pub(crate) mod clans;
pub(crate) mod client;
pub(crate) mod combat;
pub(crate) mod commerce;
mod community_board;
pub(crate) mod events;
pub(crate) mod fort;
pub(crate) mod helpers;
pub(crate) mod items;
pub(crate) mod mail;
pub(crate) mod manor;
pub(crate) mod moderation;
pub(crate) mod net;
pub use net::register_metrics;
pub mod npc;
pub(crate) mod olympiad;
pub(crate) mod panic_guard;
pub(crate) mod party;
pub mod quests;
pub mod scheduler;
pub(crate) mod script_hooks;
pub(crate) mod servitor;
pub mod session;
pub(crate) mod siege;
pub(crate) mod skills;
pub(crate) mod social;
pub(crate) mod space;
pub(crate) mod stats;
mod tasks;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testutils;
pub(crate) mod time;
pub(crate) mod upkeep;
pub mod watchdog;
pub mod world;

use crate::game_loop::character::inventory;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::game_loop::channel::{GameEvent, GameEventRx};
use crate::game_loop::world::World;
use combat::death;
use commons::number::ToNumber;
use data::GameData;
use network::NetEvent;
use network::loginlink::CommandTx;
use tracing::{info, warn};

use crate::game_loop::combat::pvp;
use crate::game_loop::items::ground_items;
use net::handle_game_event;
use npc::{ai, walkers};
use stats::regen::{REGEN_TICK_PERIOD, run_npc_regen_tick, run_regen_tick};
use watchdog::Activity;

pub const TICK: Duration = Duration::from_millis(100);

/// `None` when the interval is <= 0, which means never, not every tick.
fn ground_item_store_period(world: &World) -> Option<u64> {
    let minutes = world.cfg.general.save_dropped_item_interval_minutes;
    (minutes > 0).then(|| minutes.to_u64() * 60 * 10)
}

const TICK_OVERRUN_WARN: Duration = Duration::from_millis(50);

const AUTOSAVE_CHECK_PERIOD: u64 = 10;

pub(crate) fn tick_busy_micros() -> &'static commons::metrics::Gauge {
    static G: std::sync::OnceLock<commons::metrics::Gauge> = std::sync::OnceLock::new();
    G.get_or_init(|| commons::metrics::gauge("tick_busy_micros"))
}

pub(crate) fn tick_busy_micros_total() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("tick_busy_micros_total"))
}

pub(crate) fn ticks() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("ticks"))
}

pub(crate) fn tick_overruns() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("tick_overruns"))
}

#[derive(Clone, Default)]
pub struct Shutdown {
    requested: Arc<AtomicBool>,
    restart: Arc<AtomicBool>,
}

impl Shutdown {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
    }

    pub fn request_restart(&self) {
        self.restart.store(true, Ordering::SeqCst);
        self.request();
    }

    #[must_use]
    pub fn is_requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    /// 0 for a shutdown, 2 for a restart: the start scripts restart the server
    /// on 2.
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        if self.restart.load(Ordering::SeqCst) {
            2
        } else {
            0
        }
    }
}

pub struct GameThreadChannels {
    pub events_rx: GameEventRx,
    pub link_tx: CommandTx,
    pub login_ready_tx: tokio::sync::oneshot::Sender<()>,
    pub db_tx: db::CmdTx,
    pub data: GameData,
    pub geo: Arc<geo::GeoEngine>,
    pub path_tx: geo::worker::PathReqTx,
    pub path_finding: i32,
    pub path_cfg: data::config::geoengine::PathConfig,
    pub geoedit_path: String,
    pub max_characters_per_account: i32,
    pub delete_days: i32,
    pub starting_adena: i64,
    pub cfg: data::config::CombatConfig,
    pub security: data::config::SecurityConfig,
    pub install_scripts: fn(&mut World),
    pub heartbeat: watchdog::Heartbeat,
}

/// # Panics
///
/// When the thread cannot be started.
#[must_use]
pub fn spawn(shutdown: Shutdown, ch: GameThreadChannels) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("game-thread".to_string())
        .spawn(move || run(shutdown, ch))
        .expect("failed to spawn game thread")
}

fn run(shutdown: Shutdown, ch: GameThreadChannels) {
    let GameThreadChannels {
        events_rx,
        link_tx,
        login_ready_tx,
        db_tx,
        data,
        geo,
        path_tx,
        path_finding,
        path_cfg,
        geoedit_path,
        max_characters_per_account,
        delete_days,
        starting_adena,
        cfg,
        security,
        install_scripts,
        heartbeat,
    } = ch;
    let mut world = World::new(
        link_tx,
        max_characters_per_account,
        delete_days,
        starting_adena,
        data,
        db_tx,
    );
    install_scripts(&mut world);
    world.geo = geo;
    let stop = shutdown.clone();
    world.shutdown_signal = Some(shutdown);
    world.path = path_tx;
    world.path_finding = path_finding;
    world.path_cfg = path_cfg;
    world.geoedit_path = geoedit_path;
    world.spawn_xml_root = Some(world.data.root.clone());
    world.cfg = cfg;
    world.auth_guard.cfg = security;
    world.login.max_players = world.cfg.server.maximum_online_users;
    if !world.cfg.olympiad.enabled {
        world.quests = Arc::new(world.quests.without(&olympiad::SCRIPTS));
        info!("Olympiad: disabled.");
    }
    // Despite its name the no-quests switch drops every script, AI and events
    // included.
    if world.cfg.general.no_quests {
        world.quests = Arc::new(quests::QuestRegistry::new(Vec::new()));
        info!("ScriptEngine: NoQuests is set — no scripts registered.");
    } else if world.cfg.general.show_quest_load_in_logs
        || world.cfg.general.show_script_load_in_logs
    {
        for name in world.quests.names() {
            let is_quest = world.quests.quest_id(name).is_some_and(|id| id > 0);
            if is_quest {
                if world.cfg.general.show_quest_load_in_logs {
                    info!("Loaded quest {name}.");
                }
            } else if world.cfg.general.show_script_load_in_logs {
                info!("Loaded script {name}.");
            }
        }
    }
    // Held until the clans are loaded; only then may the login-link task
    // connect.
    world.login.ready = Some(login_ready_tx);

    boot::boot(&mut world);

    info!("GameLoop: started ({} ms tick).", TICK.as_millis());

    // Starting at "now" makes tick 0 drain what queued during boot and run its
    // boundary work at once.
    let mut deadline = Instant::now();
    let mut timings: Vec<(&'static str, Duration)> = Vec::with_capacity(24);
    while !stop.is_requested() {
        timings.clear();

        heartbeat.beat(Activity::Step("events"));
        let events = pump_events_until(&mut world, &events_rx, deadline, &heartbeat);
        let event_work = events.busy;
        timings.push(("events", event_work));

        let boundary_start = Instant::now();

        run_tick_steps(&mut world, &heartbeat, &mut timings);

        let busy = event_work + boundary_start.elapsed();
        tick_busy_micros().set(busy.as_micros().to_u64());
        tick_busy_micros_total().add(busy.as_micros().to_u64());
        ticks().incr();
        if busy > TICK_OVERRUN_WARN {
            tick_overruns().incr();
            timings.sort_by_key(|b| std::cmp::Reverse(b.1));
            let slowest = timings
                .iter()
                .take(3)
                .filter(|(_, d)| !d.is_zero())
                .map(|(name, d)| format!("{name} {:.1} ms", d.as_secs_f64() * 1000.0))
                .collect::<Vec<_>>()
                .join(", ");
            warn!(
                "GameLoop: tick {} ran {} ms (budget {} ms; slowest: {slowest}){}.",
                world.tick,
                busy.as_millis(),
                TICK.as_millis(),
                events.detail(),
            );
        }
        // An overrun tick slides the phase; the next boundary is never in the
        // past, so there are no catch-up ticks.
        deadline = std::cmp::max(deadline + TICK, Instant::now());

        world.tick += 1;

        // A panic stop is not a requested one: `main` must exit nonzero so
        // systemd restarts the server.
        if world.panics.tripped() {
            tracing::error!("GameLoop: panics keep coming; saving and stopping for a restart.");
            break;
        }
    }

    heartbeat.rest();
    info!("GameLoop: stopped after {} ticks.", world.tick);
    boot::shutdown_flush(&mut world);
}

/// The `mass_pvp` benchmark runs this same function.
fn run_tick_steps(
    world: &mut World,
    heartbeat: &watchdog::Heartbeat,
    timings: &mut Vec<(&'static str, Duration)>,
) {
    // A panic in a step body costs that step this tick, not the server.
    macro_rules! timed {
        ($name:literal, $body:expr) => {{
            heartbeat.beat(Activity::Step($name));
            let start = Instant::now();
            let ran = catch_unwind(AssertUnwindSafe(|| {
                $body;
            }));
            timings.push(($name, start.elapsed()));
            if let Err(payload) = ran {
                panic_guard::note(world, $name, payload);
            }
        }};
    }

    timed!("timers", tasks::apply_due_tasks(world));

    timed!("movement", space::visibility::movement_tick(world));
    timed!("player_combat", combat::player_combat_tick(world));
    if world.tick.is_multiple_of(space::effect_zones::SWEEP_PERIOD) {
        timed!("effect_zones", {
            space::effect_zones::effect_zone_tick(world);
            space::effect_zones::damage_zone_tick(world);
        });
    }
    if world.tick.is_multiple_of(walkers::WALKER_PERIOD) {
        timed!("walkers", walkers::walker_tick(world));
    }
    if world.tick.is_multiple_of(ai::NPC_THINK_PERIOD) {
        timed!("npc_ai", ai::npc_ai_tick(world));
        timed!("stance", combat::stance_tick(world));
        timed!("pvp_flags", pvp::pvp_flag_tick(world));
    }
    timed!("npc_regen", run_npc_regen_tick(world));
    if world.tick.is_multiple_of(REGEN_TICK_PERIOD) {
        timed!("regen", run_regen_tick(world));
        timed!("weight", stats::weight::sweep(world));
    }
    if world.tick.is_multiple_of(automation::play::tick_period()) {
        timed!("auto_play", automation::play::tick(world));
    }
    if world
        .tick
        .is_multiple_of(automation::use_items::tick_period())
    {
        timed!("auto_use", automation::use_items::tick(world));
    }
    if world
        .tick
        .is_multiple_of(crate::game_loop::clans::mastery::SWEEP_PERIOD)
    {
        timed!(
            "clan_mastery",
            crate::game_loop::clans::mastery::sweep(world)
        );
    }
    if world
        .tick
        .is_multiple_of(crate::game_loop::items::appearance::SWEEP_PERIOD)
    {
        timed!(
            "appearance",
            crate::game_loop::items::appearance::sweep(world)
        );
    }
    if world.tick.is_multiple_of(automation::potions::TICK_PERIOD) {
        timed!("auto_potions", automation::potions::tick(world));
    }
    if world
        .tick
        .is_multiple_of(mail::custom::poll_period_ticks(world))
    {
        timed!("custom_mail", mail::custom::poll(world));
    }
    if world.tick.is_multiple_of(AUTOSAVE_CHECK_PERIOD) {
        timed!("autosave", {
            net::autosave_tick(world);
            admin::gm_util::sample_max_connected(world);
        });
    }
    if world.tick.is_multiple_of(death::TELEPORT_WATCHDOG_PERIOD) {
        timed!("teleport_watchdog", death::teleport_watchdog_tick(world));
    }
    timed!("drowning", space::water::drown_tick(world));
    timed!("falling", space::falling::falling_damage_tick(world));
    // Read here rather than armed at boot: off entirely while `SaveDroppedItem`
    // is off.
    if world.cfg.general.save_dropped_item
        && let Some(period) = ground_item_store_period(world)
        && world.tick.is_multiple_of(period)
    {
        timed!("ground_item_store", ground_items::store_all(world));
    }
    // Drained every tick: a record that waits is one a crash loses.
    timed!("item_audit", inventory::drain_item_audit(world));
    timed!("item_events", quests::drain_item_events(world));
    timed!("hate_write_backs", ai::hate::settle_hate_write_backs(world));
    timed!(
        "item_lock",
        items::item_lock::drop_requests_of_removed_sweep(world)
    );
    timed!(
        "rune_skills",
        items::item_skills::sync_rune_skills_sweep(world)
    );
    timed!("session_gauges", net::refresh_session_gauges(world));
}

#[derive(Default)]
struct EventProfile {
    busy: Duration,
    handled: u32,
    kinds: [(Duration, u32); 4],
    worst: Duration,
    worst_label: Option<EventLabel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventLabel {
    Net(&'static str),
    Packet { opcode: u8, ex: Option<u16> },
    Login,
    Db,
    Path,
}

impl EventLabel {
    fn of(event: &GameEvent) -> Self {
        match event {
            GameEvent::Net(NetEvent::Received { data, .. }) => {
                let opcode = data.first().copied().unwrap_or(0);
                let ex = (opcode == network::client_packets::opcodes::EX_PACKET)
                    .then(|| {
                        network::client_packets::session::read_ex_opcode(&data[1..])
                            .map(|(sub, _)| sub)
                    })
                    .flatten();
                EventLabel::Packet { opcode, ex }
            }
            GameEvent::Net(NetEvent::Connected { .. }) => EventLabel::Net("connect"),
            GameEvent::Net(NetEvent::Disconnected { .. }) => EventLabel::Net("disconnect"),
            GameEvent::Net(NetEvent::ProtocolVersion { .. }) => EventLabel::Net("protocol"),
            GameEvent::Login(_) => EventLabel::Login,
            GameEvent::Db(_) => EventLabel::Db,
            GameEvent::Path(_) => EventLabel::Path,
            GameEvent::Monitor(_) => EventLabel::Net("monitor"),
        }
    }

    fn kind_index(self) -> usize {
        match self {
            EventLabel::Net(_) | EventLabel::Packet { .. } => 0,
            EventLabel::Login => 1,
            EventLabel::Db => 2,
            EventLabel::Path => 3,
        }
    }
}

impl std::fmt::Display for EventLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventLabel::Net(what) => write!(f, "net/{what}"),
            EventLabel::Packet {
                opcode,
                ex: Some(sub),
            } => write!(f, "packet 0x{opcode:02x}:0x{sub:04x}"),
            EventLabel::Packet { opcode, ex: _ } => write!(f, "packet 0x{opcode:02x}"),
            EventLabel::Login => write!(f, "login-link"),
            EventLabel::Db => write!(f, "db"),
            EventLabel::Path => write!(f, "path"),
        }
    }
}

const EVENT_KINDS: [&str; 4] = ["net", "login-link", "db", "path"];

impl EventProfile {
    fn record(&mut self, label: EventLabel, elapsed: Duration) {
        self.busy += elapsed;
        self.handled += 1;
        let slot = &mut self.kinds[label.kind_index()];
        slot.0 += elapsed;
        slot.1 += 1;
        if elapsed > self.worst {
            self.worst = elapsed;
            self.worst_label = Some(label);
        }
    }

    fn detail(&self) -> String {
        let Some(worst) = self.worst_label else {
            return String::new();
        };
        let mut rows: Vec<(&str, Duration, u32)> = EVENT_KINDS
            .iter()
            .zip(&self.kinds)
            .filter(|(_, (d, _))| !d.is_zero())
            .map(|(name, (d, n))| (*name, *d, *n))
            .collect();
        rows.sort_by_key(|(name, d, _)| (std::cmp::Reverse(*d), *name));
        let kinds: Vec<String> = rows
            .iter()
            .map(|(name, d, n)| format!("{name} {n}×{:.1} ms", d.as_secs_f64() * 1000.0))
            .collect();
        format!(
            "; events: {} handled, slowest single {worst} {:.1} ms, by kind: {}",
            self.handled,
            self.worst.as_secs_f64() * 1000.0,
            kinds.join(", "),
        )
    }
}

/// The deadline bounds waiting, not handling: when it has passed, everything
/// queued is still drained.
fn pump_events_until(
    world: &mut World,
    events_rx: &GameEventRx,
    deadline: Instant,
    heartbeat: &watchdog::Heartbeat,
) -> EventProfile {
    let mut profile = EventProfile::default();
    macro_rules! handle {
        ($event:expr) => {{
            let event = $event;
            let label = EventLabel::of(&event);
            heartbeat.beat(Activity::Event(label));
            let start = Instant::now();
            panic_guard::contain(
                world,
                || format!("event {label}"),
                |world| handle_game_event(world, event),
            );
            profile.record(label, start.elapsed());
        }};
    }
    loop {
        while let Ok(event) = events_rx.try_recv() {
            handle!(event);
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return profile;
        };
        if remaining.is_zero() {
            return profile;
        }
        match events_rx.recv_timeout(remaining) {
            Ok(event) => handle!(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return profile,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(remaining);
                return profile;
            }
        }
    }
}

#[cfg(test)]
mod event_profile_tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_detail_names_the_single_slowest_packet() {
        let mut p = EventProfile::default();
        p.record(
            EventLabel::Packet {
                opcode: 0x0f,
                ex: None,
            },
            ms(2),
        );
        p.record(
            EventLabel::Packet {
                opcode: 0xd0,
                ex: Some(0x005f),
            },
            ms(370),
        );
        p.record(EventLabel::Db, ms(4));

        let detail = p.detail();
        assert!(detail.contains("3 handled"), "{detail}");
        assert!(
            detail.contains("slowest single packet 0xd0:0x005f 370.0 ms"),
            "{detail}"
        );
        assert!(
            detail.ends_with("by kind: net 2×372.0 ms, db 1×4.0 ms"),
            "{detail}"
        );
        assert!(!detail.contains("path"), "{detail}");
        assert!(!detail.contains("login-link"), "{detail}");
    }

    #[test]
    fn a_flood_of_cheap_events_is_visible_as_a_count() {
        let mut p = EventProfile::default();
        for _ in 0..500 {
            p.record(
                EventLabel::Packet {
                    opcode: 0x0f,
                    ex: None,
                },
                ms(1),
            );
        }
        let detail = p.detail();
        assert!(detail.contains("500 handled"), "{detail}");
        assert!(
            detail.contains("slowest single packet 0x0f 1.0 ms"),
            "{detail}"
        );
        assert_eq!(p.busy, ms(500));
    }

    #[test]
    fn an_empty_event_phase_adds_no_clause() {
        assert_eq!(EventProfile::default().detail(), "");
        assert_eq!(EventProfile::default().busy, Duration::ZERO);
    }

    #[test]
    fn every_label_counts_against_its_service_channel() {
        assert_eq!(
            EventLabel::Packet {
                opcode: 0,
                ex: None
            }
            .kind_index(),
            EventLabel::Net("connect").kind_index()
        );
        let indices = [
            EventLabel::Net("connect").kind_index(),
            EventLabel::Login.kind_index(),
            EventLabel::Db.kind_index(),
            EventLabel::Path.kind_index(),
        ];
        assert_eq!(indices, [0, 1, 2, 3], "one slot each, in EVENT_KINDS order");
        assert!(indices.iter().all(|i| *i < EVENT_KINDS.len()));
    }
}
