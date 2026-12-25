//! `CreatureFollowTaskManager`'s normal follow for an NPC — what a script's
//! `npc.getAI().startFollow(player)` starts. Every second the NPC walks back
//! to within a fresh `Rnd.get(50, 100)` of its target, and gives up (IDLE)
//! once the target is gone or more than 3000 away.
//!
//! `AbstractAI.setIntention` stops the follow for any intention other than
//! FOLLOW or ATTACK; the NPC intention setters call [`stop_follow`].

use super::movement::chase;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::components::space::{NpcFollow, Position};
use data::model::npc::NpcAi;

/// The next point of `CreatureFollowNormalTask`'s one server-wide 1000 ms
/// schedule after `tick`: every follower is re-aimed on the same grid, not a
/// second after its own follow started.
fn next_follow_tick(tick: u64) -> u64 {
    let period = data::model::ticks::ms_to_ticks(crate::game_loop::combat::NORMAL_FOLLOW_PERIOD_MS);
    (tick / period + 1) * period
}

/// `follow`'s "if the target is too far (maybe also teleported)" bound.
const FOLLOW_ABANDON_DISTANCE: f64 = 3000.0;

/// `AbstractAI.startFollow(target)`: replace any follow, set the AI target,
/// and run the first pass at once (`addNormalFollow` calls `follow` itself).
pub(crate) fn start_follow(world: &mut World, npc_oid: i32, target_oid: i32) {
    begin_follow(world, npc_oid, target_oid, false);
}

/// `setIntention(FOLLOW, target)` → `CreatureAI.onIntentionFollow`'s
/// `startFollow`, with the FOLLOW intention kept for the move broadcast.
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

/// `AbstractAI.stopFollow()`.
pub(crate) fn stop_follow(world: &mut World, npc_oid: i32) {
    world.objects.remove_component::<NpcFollow>(&npc_oid);
}

/// `ScheduledTask::NpcFollow`: one pass, then the next one at the task's next
/// grid point.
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

/// `CreatureFollowTaskManager.follow(creature, -1)`. The port has no IDLE
/// intention; ACTIVE is the nearest, and Java's IDLE is left by the next
/// attack the same way.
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

/// One pass of `CreatureFollowTaskManager.follow(creature, -1)` toward
/// `target_oid`: a fresh `Rnd.get(50, 100)` range each pass, measured in 3D;
/// outside it the follower `moveToPawn`s back to that range. Returns `false`
/// where Java gives up — the target gone, or more than 3000 away ("maybe also
/// teleported") — and leaves the giving up to the caller: an NPC goes idle, a
/// summon `setFollowStatus(false)`.
///
/// A Clone Attack clone runs `DoppelgangerAI.moveToPawn`, which walks to a
/// random point within the range of the target on each axis
/// (`pawn ± Rnd.get(-offset, offset)`, the target's z) and announces it with
/// `MoveToLocation` rather than `MoveToPawn`.
pub(crate) fn follow_step(world: &mut World, npc_oid: i32, target_oid: i32) -> bool {
    let (Some(me), Some(target)) = (
        world.objects.get_component::<Position>(&npc_oid).copied(),
        world
            .objects
            .get_component::<Position>(&target_oid)
            .copied(),
    ) else {
        return false;
    };
    let range = world.draw_range(50, 100);
    let (dx, dy, dz) = (
        f64::from(target.x - me.x),
        f64::from(target.y - me.y),
        f64::from(target.z - me.z),
    );
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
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

/// `ai.setIntention(IDLE)`, which also stops the follow.
pub(crate) fn give_up(world: &mut World, npc_oid: i32) {
    stop_follow(world, npc_oid);
    super::set_active_intention(world, npc_oid);
}
