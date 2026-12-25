//! Force charges: Java's ten-minute charge decay and the spend/reset/clear
//! helpers.

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;

/// Java's ten-minute Force decay: `restartChargeTask` (`restart`) on every
/// `setCharges` or partial spend, `stopChargeTask` when a spend empties the
/// pool, `ResetChargesTask` clearing it when the timer runs out.
///
/// Arming and the stale check both live here so the two halves cannot drift.
pub(crate) fn arm_charge_decay(world: &mut World, player_oid: i32, restart: bool) {
    /// `ThreadPool.schedule(new ResetChargesTask(this), 600000)`.
    const CHARGE_DECAY_TICKS: u64 = 6_000;

    let seq = world.next_decay_task_seq();
    let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&player_oid)
    else {
        return;
    };
    p.charges_seq = seq;
    // The bump alone is `stopChargeTask`: it invalidates the pending task and
    // arms nothing, so nothing fires.
    if !restart {
        return;
    }
    world.scheduler.schedule(
        world.tick + CHARGE_DECAY_TICKS,
        ScheduledTask::ResetCharges { player_oid, seq },
    );
}

/// `Player.decreaseCharges(count)`: refuses (`false`) when the pool holds
/// fewer than `count`, otherwise spends them, restarts or stops the decay
/// timer, and sends the `EtcStatusUpdate` — even for a count of 0.
pub(crate) fn decrease_charges(world: &mut World, player_oid: i32, count: i32) -> bool {
    let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&player_oid)
    else {
        return false;
    };
    if p.charges < count {
        return false;
    }
    p.charges -= count;
    let restart = p.charges != 0;
    arm_charge_decay(world, player_oid, restart);
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, player_oid);
    }
    true
}

/// `ResetChargesTask.run` → `clearCharges`, unless a later change replaced it.
pub(crate) fn reset_charges(world: &mut World, player_oid: i32, seq: u64) {
    let stale = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_none_or(|p| p.charges_seq != seq);
    if !stale {
        clear_charges(world, player_oid);
    }
}

/// `Player.clearCharges` — the pool and the `EtcStatusUpdate` that empties
/// the Force gauge on screen. Java leaves a pending `ResetChargesTask`
/// running, so the seq is not bumped.
pub(crate) fn clear_charges(world: &mut World, player_oid: i32) {
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&player_oid)
    {
        p.charges = 0;
    }
    if let Some(client_id) = client_for_player(world, player_oid) {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, player_oid);
    }
}
