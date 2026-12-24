//! Chase re-aim cadence — `CreatureFollowTaskManager`'s attack-follow task.
//!
//! `maybeMoveToPawn` hands a creature pawn to `startFollow(target, offset)`,
//! which registers it with the **attack** follow task:
//! `schedulePriorityTaskAtFixedRate(new CreatureFollowAttackTask(), 500, 500)`.
//! That task — not the think — re-issues `moveToPawn` toward the pawn's live
//! position whenever the follower is outside the follow range, and
//! `moveToPawn`'s own `_moveToPawnTimeout` (1 s) holds a re-aim toward the same
//! pawn at the same offset while the walk is still running.
//!
//! So Java re-aims once a second, on the 500 ms grid: the first re-aim after
//! the click lands 1.0–1.5 s in (the click's own `follow()` is off the grid),
//! every later one exactly 1 s apart. A walk that ended out of reach waits for
//! the next grid point (0–500 ms) before it is re-issued; the port used to
//! re-issue it on the very tick the walk ended. `ARRIVED_REVALIDATE` (2 s into
//! a leg longer than 3 s) is a *think*, not a re-aim — it only reads the
//! engage gate.
//!
//! Test-world geometry as in `chase_parity_tests`: melee reach 39, slack band
//! (39, 139]. The grid is `world.tick % 5 == 0`.

use super::*;
use crate::game_loop;
use crate::model::components::space::{Following, Movement, Position};
use crate::scheduler::ms_to_ticks;

const PLAYER_OID: i32 = 3001;

fn spawn_gremlin(world: &mut World, npc_oid: i32, x: i32) {
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, x, 0, 0, 5000, 30);
    world
        .npc_regions
        .entry(extra.1.0)
        .or_default()
        .push(npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = game_loop::npc::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
}

/// The player at the origin attacks a gremlin at `x`, the click landing on
/// `click_tick`.
fn attack_gremlin_at(
    x: i32,
    npc_oid: i32,
    click_tick: u64,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER_OID, 0, 0);
    spawn_gremlin(&mut world, npc_oid, x);
    world.tick = click_tick;
    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    drain(&mut rx);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    (world, rx)
}

/// `MoveToPawn` packets the player broadcast for itself.
fn player_move_to_pawns(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::MOVE_TO_PAWN
                && i32::from_le_bytes(p[1..5].try_into().unwrap()) == PLAYER_OID
        })
        .count()
}

/// Runs the world up to `last_tick` and returns every tick the player re-aimed.
fn re_aim_ticks(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    last_tick: u64,
) -> Vec<u64> {
    let mut ticks = Vec::new();
    while world.tick < last_tick {
        advance_world(world, 1);
        if player_move_to_pawns(rx) > 0 {
            ticks.push(world.tick);
        }
    }
    ticks
}

fn swung(rx: &mut UnboundedReceiver<bytes::Bytes>) -> bool {
    drain(rx)
        .iter()
        .any(|p| p[0] == server_packets::opcodes::ATTACK)
}

/// The attack-follow task period is 5 ticks; the `moveToPawn` throttle 10.
#[test]
fn the_attack_follow_grid_is_500_ms() {
    assert_eq!(ms_to_ticks(500u64), 5);
    assert_eq!(ms_to_ticks(1000u64), 10);
}

/// A click on a grid point: the walk is re-aimed at the live position exactly
/// once a second for as long as the chase runs — not every 2 s, and not only on
/// legs longer than 3 s.
#[test]
fn a_chase_re_aims_once_a_second() {
    let (mut world, mut rx) = attack_gremlin_at(2000, NPC_OID + 41, 0);
    assert_eq!(player_move_to_pawns(&mut rx), 1, "the click paths at once");
    assert_eq!(
        re_aim_ticks(&mut world, &mut rx, 40),
        vec![10, 20, 30, 40],
        "one re-aim per second"
    );
    assert!(
        world
            .objects
            .get_component::<Movement>(&PLAYER_OID)
            .is_some()
    );
}

/// A click between grid points: `addAttackFollow`'s immediate `follow()` paths
/// on the click tick, but the throttle is only re-tested by the 500 ms task, so
/// the first re-aim waits for the first grid point at least 1 s later (tick
/// 15 for a click on tick 3, not 13) and the cadence is 1 s from there.
#[test]
fn an_off_grid_click_re_aims_on_the_task_grid() {
    let (mut world, mut rx) = attack_gremlin_at(2000, NPC_OID + 42, 3);
    assert_eq!(player_move_to_pawns(&mut rx), 1, "the click paths at once");
    assert_eq!(re_aim_ticks(&mut world, &mut rx, 36), vec![15, 25, 35]);
}

/// Re-aiming follows the pawn: after the target moves, the next re-aim's walk
/// ends near its new position.
#[test]
fn a_re_aim_walks_toward_the_live_position() {
    let npc_oid = NPC_OID + 43;
    let (mut world, mut rx) = attack_gremlin_at(2000, npc_oid, 0);
    drain(&mut rx);
    advance_world(&mut world, 5);
    world
        .objects
        .get_component_mut::<Position>(&npc_oid)
        .unwrap()
        .y = 600;
    advance_world(&mut world, 4);
    let before_dest_y = world
        .objects
        .get_component::<Movement>(&PLAYER_OID)
        .unwrap()
        .0
        .dest_y;
    assert_eq!(before_dest_y, 0, "tick 9: still the click's walk");
    advance_world(&mut world, 1);
    let after_dest_y = world
        .objects
        .get_component::<Movement>(&PLAYER_OID)
        .unwrap()
        .0
        .dest_y;
    assert!(
        after_dest_y > 500,
        "tick 10 re-aims at y 600 (got {after_dest_y})"
    );
}

/// A walk that ended out of reach is not re-issued by the think: the follow task
/// re-issues it at its next grid point.
#[test]
fn an_ended_walk_waits_for_the_next_follow_task_run() {
    let (mut world, mut rx) = attack_gremlin_at(1000, NPC_OID + 44, 0);
    advance_world(&mut world, 7);
    drain(&mut rx);
    crate::game_loop::space::position::stop_movement(&mut world, PLAYER_OID);
    drain(&mut rx);

    combat::player_combat_tick(&mut world);
    assert!(
        world
            .objects
            .get_component::<Movement>(&PLAYER_OID)
            .is_none(),
        "tick 7: the think returns without moving"
    );
    assert!(
        world
            .objects
            .get_component::<Following>(&PLAYER_OID)
            .is_some()
    );
    for tick in [8, 9] {
        advance_world(&mut world, 1);
        assert_eq!(world.tick, tick);
        assert!(
            world
                .objects
                .get_component::<Movement>(&PLAYER_OID)
                .is_none(),
            "tick {tick}: still waiting for the follow task"
        );
        assert_eq!(player_move_to_pawns(&mut rx), 0);
    }
    advance_world(&mut world, 1);
    assert!(
        world
            .objects
            .get_component::<Movement>(&PLAYER_OID)
            .is_some(),
        "tick 10: the follow task re-issues the walk"
    );
    assert_eq!(player_move_to_pawns(&mut rx), 1);
}

/// The grid gates only the follow task: a walk that ends inside the slack band
/// engages on that same think, on or off the grid.
#[test]
fn an_ended_walk_inside_the_slack_engages_off_the_grid() {
    let npc_oid = NPC_OID + 45;
    let (mut world, mut rx) = attack_gremlin_at(100, npc_oid, 0);
    advance_world(&mut world, 2);
    assert!(!world.tick.is_multiple_of(5));
    drain(&mut rx);
    crate::game_loop::space::position::stop_movement(&mut world, PLAYER_OID);
    let px = world
        .objects
        .get_component::<Position>(&PLAYER_OID)
        .unwrap()
        .x;
    world
        .objects
        .get_component_mut::<Position>(&npc_oid)
        .unwrap()
        .x = px + 100;
    for _ in 0..4 {
        world.force_rolls([0, 0, 0, 99, 10]);
    }
    combat::player_combat_tick(&mut world);
    assert!(swung(&mut rx));
}
