//! Boot-time world population and the shutdown flush — the ordered subsystem
//! registry `run` used to inline.

use super::commerce::offline_trade;
use super::events;
use super::items::cursed_weapon;
use super::manor;
use super::moderation::bot_report;
use super::net;
use super::olympiad;
use super::space::boats;
use super::upkeep::daily_tasks;
use super::upkeep::restart;
use crate::game_loop::items::ground_items;
use crate::game_loop::npc::area;
use crate::game_loop::npc::bosses::boss_respawn;
use crate::game_loop::npc::doors;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
/// The boot sequence: place the static world content and arm the self-
/// rescheduling cycles before accepting anyone in.
pub(super) fn boot(world: &mut World) {
    // Java `GameServer`: SpawnData.getInstance().init() — place the static
    // world content before accepting anyone in.
    crate::game_loop::npc::spawn::spawn_all(world);
    // DoorData's boot spawn (entities + BY_TIME cycles; the collision grid
    // was registered into the GeoEngine in main.rs, before it was shared).
    crate::game_loop::npc::doors::spawn_doors(world);
    doors::start_time_cycles(world);
    crate::game_loop::space::static_objects::spawn_static_objects(world);
    // Java `DailyResetManager`: the daily 06:30 reset (recommends + vitality
    // refill). Scheduled once here; the task reschedules itself every 24 h.
    daily_tasks::schedule_initial_daily_reset(world);
    bot_report::schedule_initial_points_reset(world);
    restart::schedule_server_restart(world);
    // Grand bosses spawn/respawn once their data lands — the `grandboss_data`
    // table arrives asynchronously as `DbEvent::GrandBossesLoaded`, so
    // `grand_boss::resolve_at_boot` runs from that handler, not
    // here where `world.grand_bosses` is still empty. Their five-minute
    // `storeMe` beat starts now.
    world.scheduler.schedule(
        world.tick + crate::game_loop::npc::bosses::grand_boss::STORE_INTERVAL_TICKS,
        ScheduledTask::GrandBossStore,
    );
    boats::spawn_boats(world);
    // `AirShipGludioGracia`: the regularly scheduled airship.
    crate::game_loop::space::airships::spawn_gludio_gracia(world);
    crate::game_loop::space::shuttles::spawn_all(world);
    crate::game_loop::space::fences::spawn_all(world);
    // Script-owned area NPCs (the Mammons, Eilhalder, the day/night groups).
    area::spawn_at_boot(world);
    // Each event's `config.xml` cron schedule (Java's per-event `loadConfig`).
    events::schedule_at_boot(world);
    events::long_time_event::init_all(world, commons::util::now_millis());
    // Java `CreatureSeeTaskManager`: the 1 s creature-see scan behind
    // `addCreatureSeeId` (G22). Armed once; the sweep re-arms itself.
    world
        .scheduler
        .schedule(world.tick + 10, ScheduledTask::CreatureSeeSweep);
    // The Monster Race starts from its DB-load event
    // (`DbEvent::MdtLoaded` → `monster_race::on_mdt_loaded`), which seeds the
    // race number from the loaded history before beginning the cycle.
}

/// The ordered shutdown saves (Java `Shutdown` save-all): everything queued
/// here drains ahead of the `DbCommand::Shutdown` `main` sends after this
/// thread joins.
///
/// Each save is guarded on its own: the flush also runs after repeated panics
/// (`panic_guard`), and one that fails must not cost the rest.
pub(super) fn shutdown_flush(world: &mut World) {
    fn save(world: &mut World, name: &str, f: impl FnOnce(&mut World)) {
        crate::game_loop::panic_guard::contain(world, || format!("the shutdown step {name}"), f);
    }
    // `Shutdown.disconnectAllCharacters`: every player in the world is sent
    // `ServerClose` (`Disconnection.storeAndDeleteWith(ServerClose)`), so the
    // client goes back to its login screen instead of reporting a lost
    // connection. The store half is `save_all_players` below.
    let clients: Vec<u32> = world.in_game_clients().map(|(cid, _)| cid).collect();
    for cid in clients {
        crate::game_loop::helpers::send_to_client(
            world,
            cid,
            network::server_packets::server_close(),
        );
    }
    // Persist every still-online player so level/exp/position survive the
    // restart (Java `Shutdown` save-all). These `StorePlayer` commands queue
    // ahead of the `DbCommand::Shutdown` `main` sends only after this thread
    // joins, so the DB thread drains them first.
    save(world, "net::save_all_players", |world| {
        net::save_all_players(world);
    });
    // `Shutdown` → `OfflineTraderTable.storeOffliners()` — only meaningful with
    // realtime storing off; with it on (this dist) the rows are already current
    // and Java skips the sweep entirely.
    save(world, "offline_trade::store_offliners", |world| {
        offline_trade::store_offliners(world);
    });
    // `Shutdown` → `BotReportTable.saveReportedCharData()`.
    save(world, "bot_report::save_reports", |world| {
        bot_report::save_reports(world);
    });
    // `DBSpawnManager.updateDb` — every living raid boss's current HP/MP, so a
    // restart mid-fight resumes at the HP the boss was left on.
    save(world, "boss_respawn::save_all_bosses", |world| {
        boss_respawn::save_all_bosses(world);
    });
    // `GrandBossManager.storeMe` at `cleanUp`: the grand bosses' place and HP.
    save(world, "npc::bosses::grand_boss::store_all", |world| {
        crate::game_loop::npc::bosses::grand_boss::store_all(world);
    });
    // `Olympiad.saveOlympiadStatus` — the period row + every noble's points.
    save(world, "olympiad::save_all", |world| {
        olympiad::save_all(world);
    });
    // `Shutdown` → `CursedWeaponsManager.saveData()`: every live weapon's row.
    // Only `activate`/`increaseKills` write it during play, so without this the
    // kill tally and the time already burned off a wielded weapon are lost on
    // restart — it would come back with its count and deadline as of pickup.
    save(world, "cursed_weapon::save_all", |world| {
        cursed_weapon::save_all(world);
    });
    // `Shutdown`: "Save all manor data", guarded by `!ALT_MANOR_SAVE_ALL_ACTIONS`
    // exactly as Java guards it — with per-action saving on, the rows are
    // already current and the sweep is redundant.
    save(world, "manor::save_all_on_shutdown", |world| {
        manor::save_all_on_shutdown(world);
    });
    // `Shutdown` → `ItemsOnGroundManager.saveInDb()`: the ground set is
    // in-memory between periodic writes, so without this every item dropped
    // since the last one is lost. A no-op while `SaveDroppedItem` is off.
    save(world, "ground_items::store_all", |world| {
        ground_items::store_all(world);
    });
}
