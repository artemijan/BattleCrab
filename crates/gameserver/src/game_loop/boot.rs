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
pub(super) fn boot(world: &mut World) {
    crate::game_loop::npc::spawn::spawn_all(world);
    // The door collision grid is already registered: main.rs does it before the
    // geo engine is shared.
    crate::game_loop::npc::doors::spawn_doors(world);
    doors::start_time_cycles(world);
    crate::game_loop::space::static_objects::spawn_static_objects(world);
    daily_tasks::schedule_initial_daily_reset(world);
    bot_report::schedule_initial_points_reset(world);
    restart::schedule_server_restart(world);
    // Grand bosses are not spawned here: their data arrives later as
    // `DbEvent::GrandBossesLoaded`, whose handler spawns them.
    world.scheduler.schedule(
        world.tick + crate::game_loop::npc::bosses::grand_boss::STORE_INTERVAL_TICKS,
        ScheduledTask::GrandBossStore,
    );
    boats::spawn_boats(world);
    crate::game_loop::space::airships::spawn_gludio_gracia(world);
    crate::game_loop::space::shuttles::spawn_all(world);
    crate::game_loop::space::fences::spawn_all(world);
    area::spawn_at_boot(world);
    events::schedule_at_boot(world);
    events::long_time_event::init_all(world, commons::util::now_millis());
    world
        .scheduler
        .schedule(world.tick + 10, ScheduledTask::CreatureSeeSweep);
    // The Monster Race starts from `DbEvent::MdtLoaded`, which seeds the race
    // number before the cycle begins.
}

/// Saves queued here drain before the `DbCommand::Shutdown` that `main` sends.
/// Each is guarded on its own, so one failure does not cost the rest.
pub(super) fn shutdown_flush(world: &mut World) {
    fn save(world: &mut World, name: &str, f: impl FnOnce(&mut World)) {
        crate::game_loop::panic_guard::contain(world, || format!("the shutdown step {name}"), f);
    }
    let clients: Vec<u32> = world.in_game_clients().map(|(cid, _)| cid).collect();
    for cid in clients {
        crate::game_loop::helpers::send_to_client(
            world,
            cid,
            network::server_packets::server_close(),
        );
    }
    save(world, "net::save_all_players", |world| {
        net::save_all_players(world);
    });
    save(world, "offline_trade::store_offliners", |world| {
        offline_trade::store_offliners(world);
    });
    save(world, "bot_report::save_reports", |world| {
        bot_report::save_reports(world);
    });
    save(world, "boss_respawn::save_all_bosses", |world| {
        boss_respawn::save_all_bosses(world);
    });
    save(world, "npc::bosses::grand_boss::store_all", |world| {
        crate::game_loop::npc::bosses::grand_boss::store_all(world);
    });
    save(world, "olympiad::save_all", |world| {
        olympiad::save_all(world);
    });
    save(world, "cursed_weapon::save_all", |world| {
        cursed_weapon::save_all(world);
    });
    save(world, "manor::save_all_on_shutdown", |world| {
        manor::save_all_on_shutdown(world);
    });
    save(world, "ground_items::store_all", |world| {
        ground_items::store_all(world);
    });
}
