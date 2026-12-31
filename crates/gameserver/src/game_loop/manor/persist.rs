use super::castle_owner_clan_id;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use commons::number::ToNumber;
pub(super) fn save_after_action(world: &World, castle_id: i32) {
    if world.cfg.general.alt_manor_save_all_actions {
        store_manor(world, castle_id);
    }
}

pub(crate) fn reset_manor_data(world: &mut World, castle_id: i32) {
    if !world.cfg.general.allow_manor {
        return;
    }
    world.manor.reset(castle_id);
    save_after_action(world, castle_id);
}

pub(crate) fn handle_autosave(world: &mut World) {
    for castle_id in world.castles.iter().map(|c| c.id).collect::<Vec<_>>() {
        store_manor(world, castle_id);
    }
    arm_autosave(world);
}

pub(crate) fn arm_autosave(world: &mut World) {
    if world.cfg.general.alt_manor_save_all_actions {
        return;
    }
    let hours = world.cfg.general.alt_manor_save_period_rate.max(1).to_u64();
    let delay = hours * 3600 * TICKS_PER_SECOND;
    world
        .scheduler
        .schedule(world.tick + delay, ScheduledTask::ManorAutosave);
}

pub(crate) fn save_all_on_shutdown(world: &World) {
    if world.cfg.general.alt_manor_save_all_actions {
        return;
    }
    for castle in &world.castles {
        store_manor(world, castle.id);
    }
}

pub(super) fn store_manor(world: &World, castle_id: i32) {
    let mut production = Vec::new();
    let mut procure = Vec::new();
    for next_period in [false, true] {
        production.extend(
            world
                .manor
                .seed_production(castle_id, next_period)
                .iter()
                .map(|line| db::ManorRow {
                    castle_id,
                    next_period,
                    line: line.clone(),
                }),
        );
        procure.extend(
            world
                .manor
                .crop_procure(castle_id, next_period)
                .iter()
                .map(|line| db::ManorRow {
                    castle_id,
                    next_period,
                    line: line.clone(),
                }),
        );
    }
    let _ = world.db.send(db::DbCommand::StoreManor {
        castle_id,
        production,
        procure,
    });
}

pub(super) fn notify_leader(world: &World, castle_id: i32, message_id: i16) {
    let Some(leader_oid) = castle_owner_clan_id(world, castle_id)
        .and_then(|clan_id| world.clans.get(&clan_id))
        .map(|clan| clan.leader_id)
        .filter(|&oid| oid != 0)
    else {
        return;
    };
    send_sm_bare_to_player(world, leader_oid, message_id);
}
