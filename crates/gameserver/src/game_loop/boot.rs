//! Boot-time world population and the shutdown flush — the ordered subsystem
//! registry `run` used to inline.

use super::commerce::offline_trade;
use super::events;
use super::items::cursed_weapon;
use super::manor;
use super::moderation::bot_report;
use super::net;
use super::olympiad;
use super::upkeep::daily_tasks;
use super::upkeep::restart;
use crate::game_loop::items::ground_items;
use crate::game_loop::npc::area;
use crate::game_loop::npc::bosses::boss_respawn;
use crate::game_loop::npc::doors;
use crate::scheduler::ScheduledTask;
use crate::world::World;
/// The boot sequence: place the static world content and arm the self-
/// rescheduling cycles before accepting anyone in.
pub(super) fn boot(world: &mut World) {
    // Java `GameServer`: SpawnData.getInstance().init() — place the static
    // world content before accepting anyone in.
    crate::game_loop::npc::spawn_all(world);
    // DoorData's boot spawn (entities + BY_TIME cycles; the collision grid
    // was registered into the GeoEngine in main.rs, before it was shared).
    crate::model::door::spawn_doors(world);
    doors::start_time_cycles(world);
    crate::model::static_object::spawn_static_objects(world);
    // Java `GameServer`: FenceData.getInstance().
    crate::game_loop::space::fences::spawn_at_boot(world);
    // Java `GameServer`: ShuttleData.getInstance().
    crate::game_loop::space::shuttles::spawn_at_boot(world);
    // Java `DailyResetManager`: the daily 06:30 reset (recommends + vitality
    // refill). Scheduled once here; the task reschedules itself every 24 h.
    daily_tasks::schedule_initial_daily_reset(world);
    crate::game_loop::clans::reward::schedule_variable_store(world);
    crate::game_loop::clans::pledge_v3::schedule_rank_update(world);
    bot_report::schedule_initial_points_reset(world);
    restart::schedule_server_restart(world);
    crate::game_loop::upkeep::shutdown::start_precautionary(world);
    // Java `GameServer`: `PartyMatchingHistoryTable.getInstance()`.
    let _ = world
        .db
        .send(crate::db::DbCommand::LoadPartyMatchingHistory);
    // Grand bosses spawn once their data lands — the `grandboss_data` table
    // arrives asynchronously as `DbEvent::GrandBossesLoaded`, so the boss
    // scripts' `on_grand_bosses_loaded` runs from that handler, not here
    // where `world.grand_bosses` is still empty.
    // Script-owned area NPCs (Toma is not in the spawn data — his script
    // places and relocates him).
    area::spawn_at_boot(world);
    // Each event's `config.xml` cron schedule (Java's per-event `loadConfig`).
    events::schedule_at_boot(world);
    // The Balok script's daily start.
    crate::game_loop::npc::bosses::balok::schedule_at_boot(world, commons::util::now_millis());
    // `LeonasDungeonManager`'s weekly reset (its table arrives from the DB
    // boot load).
    crate::game_loop::events::leonas_dungeon::schedule_at_boot(world, commons::util::now_millis());
    // `ClanDungeonRankingManager`'s, likewise.
    crate::game_loop::events::clan_dungeon::schedule_at_boot(world, commons::util::now_millis());
    // Every `LongTimeEvent` script's constructor, then the scripts' own
    // in-period loads.
    crate::game_loop::events::long_time_event::init_all(world, commons::util::now_millis());
    crate::game_loop::events::letter_collector::init(world);
    crate::game_loop::events::unique_gacha::init(world);
    crate::game_loop::events::keber::init(world, commons::util::now_millis());
    crate::game_loop::events::holiday::init(world, commons::util::now_millis());
    crate::game_loop::events::golden_wheel::init(world);
    crate::game_loop::events::black_coupon::init(world);
    crate::game_loop::events::cross_event::init(world, commons::util::now_millis());
    crate::game_loop::events::balthus::load(world, commons::util::now_millis());
    // `Script.onLoad`: the scripts that build their world at load (the shared
    // hunting zones' permanent instances).
    crate::game_loop::quests::dispatch::notify_load(world);
    // `ItemLifeTimeTaskManager`'s 1 s sweep.
    crate::game_loop::items::item_lifetime::start(world);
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
pub(super) fn shutdown_flush(world: &mut World) {
    // Persist every still-online player so level/exp/position survive the
    // restart (Java `Shutdown` save-all). These `StorePlayer` commands queue
    // ahead of the `DbCommand::Shutdown` `main` sends only after this thread
    // joins, so the DB thread drains them first.
    net::save_all_players(world);
    // `Shutdown` → `OfflineTraderTable.storeOffliners()` — only meaningful with
    // realtime storing off; with it on (this dist) the rows are already current
    // and Java skips the sweep entirely.
    offline_trade::store_offliners(world);
    // `Shutdown` → `OfflinePlayTable.storeOfflineGroups()`, before the players
    // are disconnected (their parties are still standing here).
    crate::game_loop::automation::offline_play::store_offline_groups(world);
    // `Shutdown` → `BotReportTable.saveReportedCharData()`.
    bot_report::save_reports(world);
    // `DBSpawnManager.updateDb` — every living raid boss's current HP/MP, so a
    // restart mid-fight resumes at the HP the boss was left on.
    boss_respawn::save_all_bosses(world);
    // `GrandBossManager.cleanUp` → `storeMe`.
    crate::game_loop::grand_boss::store_me(world);
    // `Olympiad.saveOlympiadStatus` — the period row + every noble's points.
    olympiad::save_all(world);
    // `Hero.shutdown()`: the heroes' words.
    olympiad::store_hero_messages(world);
    // `Shutdown` → `CursedWeaponsManager.saveData()`: every live weapon's row.
    // Only `activate`/`increaseKills` write it during play, so without this the
    // kill tally and the time already burned off a wielded weapon are lost on
    // restart — it would come back with its count and deadline as of pickup.
    cursed_weapon::save_all(world);
    // `Shutdown`: "Save all manor data", guarded by `!ALT_MANOR_SAVE_ALL_ACTIONS`
    // exactly as Java guards it — with per-action saving on, the rows are
    // already current and the sweep is redundant.
    manor::save_all_on_shutdown(world);
    // `Shutdown` → `ItemsOnGroundManager.saveInDb()`: the ground set is
    // in-memory between periodic writes, so without this every item dropped
    // since the last one is lost. A no-op while `SaveDroppedItem` is off.
    ground_items::store_all(world);
    // `ClanTable.shutdown` → each clan's `getVariables().saveNow()`.
    crate::game_loop::clans::reward::store_all_variables(world);
    // `Shutdown` → `RevengeHistoryManager.storeMe()`.
    crate::game_loop::character::revenge::store_me(world);
    // `Shutdown` → `WorldExchangeManager.storeMe()`: the lazy listing rows.
    crate::game_loop::commerce::world_exchange::store_me(world);
    // `Shutdown` → `BlackCouponManager.storeMe()`: the destroyed items.
    crate::game_loop::events::black_coupon::store_me(world);
    // `Shutdown` → `PrisonManager.savePrisoners()`.
    crate::game_loop::character::prison::store_on_shutdown(world);
    // `Shutdown` → `PartyMatchingHistoryTable.storeMe()`.
    let rows = world.matching_rooms.history.iter().cloned().collect();
    let _ = world
        .db
        .send(crate::db::DbCommand::StorePartyMatchingHistory { rows });
}
