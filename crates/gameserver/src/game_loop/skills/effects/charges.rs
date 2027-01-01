use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::Player;

/// Cancels the running decay; `restart` starts it over.
pub(crate) fn set_charges(world: &mut World, player_oid: i32, charges: i32, restart: bool) {
    const CHARGE_DECAY_TICKS: u64 = 6_000;

    let seq = world.next_decay_task_seq();
    let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&player_oid)
    else {
        return;
    };
    p.charges = charges;
    p.charges_seq = seq;
    // The bump alone cancels the pending task.
    if !restart {
        return;
    }
    world.scheduler.schedule(
        world.tick + CHARGE_DECAY_TICKS,
        ScheduledTask::ResetCharges { player_oid, seq },
    );
}

pub(crate) fn decrease_charges(world: &mut World, player_oid: i32, count: i32) -> bool {
    let Some(held) = world.comp_opt::<Player>(player_oid).map(|p| p.charges) else {
        return false;
    };
    if held < count {
        return false;
    }
    let left = held - count;
    set_charges(world, player_oid, left, left != 0);
    crate::game_loop::helpers::send_etc_status_update(world, player_oid);
    true
}

pub(crate) fn run_decay(world: &mut World, player_oid: i32, seq: u64) {
    let Some(p) = world.comp_opt::<Player>(player_oid) else {
        return;
    };
    if p.charges_seq == seq {
        clear_charges(world, player_oid);
    } else if p.souls_seq == seq {
        super::souls::clear_souls(world, player_oid);
    }
}

/// The pending decay task is left running, so the seq is not bumped.
pub(crate) fn clear_charges(world: &mut World, player_oid: i32) {
    world.comp_edit(player_oid, |p: &mut Player| p.charges = 0);
    crate::game_loop::helpers::send_etc_status_update(world, player_oid);
}
