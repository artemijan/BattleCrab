use super::movement::chase;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use data::model::components::space::NpcFollow;
use data::model::npc::NpcAi;

/// All followers are re-aimed on one server-wide 1 s grid, not a second after
/// their own follow started.
fn next_follow_tick(tick: u64) -> u64 {
    let period = data::model::ticks::ms_to_ticks(crate::game_loop::combat::NORMAL_FOLLOW_PERIOD_MS);
    (tick / period + 1) * period
}

const FOLLOW_ABANDON_DISTANCE: f64 = 3000.0;

pub(crate) fn start_follow(world: &mut World, npc_oid: i32, target_oid: i32) {
    begin_follow(world, npc_oid, target_oid, false);
}

pub(crate) fn start_follow_intention(world: &mut World, npc_oid: i32, target_oid: i32) {
    begin_follow(world, npc_oid, target_oid, true);
}

fn begin_follow(world: &mut World, npc_oid: i32, target_oid: i32, follow_intention: bool) {
    stop_follow(world, npc_oid);
    let seq = world.next_request_seq();
    world.objects.add_components(
        &npc_oid,
        NpcFollow {
            target_object_id: target_oid,
            seq,
            follow_intention,
        },
    );
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = target_oid;
    }
    follow(world, npc_oid);
    world.scheduler.schedule(
        next_follow_tick(world.tick),
        ScheduledTask::NpcFollow { npc_oid, seq },
    );
}

pub(crate) fn stop_follow(world: &mut World, npc_oid: i32) {
    world.objects.remove_component::<NpcFollow>(&npc_oid);
}

pub(crate) fn handle_npc_follow(world: &mut World, npc_oid: i32, seq: u64) {
    let live = world
        .objects
        .get_component::<NpcFollow>(&npc_oid)
        .is_some_and(|f| f.seq == seq);
    if !live {
        return;
    }
    follow(world, npc_oid);
    if world
        .objects
        .get_component::<NpcFollow>(&npc_oid)
        .is_some_and(|f| f.seq == seq)
    {
        world.scheduler.schedule(
            next_follow_tick(world.tick),
            ScheduledTask::NpcFollow { npc_oid, seq },
        );
    }
}

fn follow(world: &mut World, npc_oid: i32) {
    let Some(target_oid) = world
        .objects
        .get_component::<NpcFollow>(&npc_oid)
        .map(|f| f.target_object_id)
    else {
        return;
    };
    if !follow_step(world, npc_oid, target_oid) {
        give_up(world, npc_oid);
    }
}

/// Returns `false` once the target is gone or more than 3000 away; the caller
/// does the giving up. A Clone Attack clone walks to a random point near the
/// target and announces it with `MoveToLocation`, not `MoveToPawn`.
pub(crate) fn follow_step(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    let Some((me, target)) = positions_of(world, npc_oid, target_oid) else {
        return false;
    };
    let range = world.draw_range(50, 100);
    let distance = me.distance_3d(&target);
    if distance <= f64::from(range) {
        return true;
    }
    if distance > FOLLOW_ABANDON_DISTANCE {
        return false;
    }
    if crate::game_loop::npc::doppelganger::is_doppelganger(world, npc_oid) {
        let x = target.x + world.draw_range(-range, range);
        let y = target.y + world.draw_range(-range, range);
        super::movement::move_npc_to(world, npc_oid, x, y, target.z);
    } else {
        chase(world, npc_oid, target_oid, f64::from(range));
    }
    true
}

pub(crate) fn give_up(world: &mut World, npc_oid: i32) {
    stop_follow(world, npc_oid);
    super::set_active_intention(world, npc_oid);
}
