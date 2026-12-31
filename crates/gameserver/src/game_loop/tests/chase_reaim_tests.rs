//! The follow task re-aims on a 500 ms grid (`world.tick % 5 == 0`) and
//! `moveToPawn` throttles to 1 s, so a chase re-aims once a second.

use super::chase_parity_tests::{assert_think_swings, attack_gremlin_on_tick};
use super::*;
use data::model::components::space::{Following, Movement};

const PLAYER_OID: i32 = 3001;

fn player_move_to_pawns(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| {
            p[0] == server_packets::opcodes::MOVE_TO_PAWN
                && i32::from_le_bytes(p[1..5].try_into().unwrap()) == PLAYER_OID
        })
        .count()
}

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

#[test]
fn a_chase_re_aims_once_a_second() {
    let (mut world, mut rx, _npc_oid) = attack_gremlin_on_tick(2000, 0);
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

/// After an off-grid click the first re-aim waits for the first grid point at
/// least 1 s later (tick 15 for a click on tick 3).
#[test]
fn an_off_grid_click_re_aims_on_the_task_grid() {
    let (mut world, mut rx, _npc_oid) = attack_gremlin_on_tick(2000, 3);
    assert_eq!(player_move_to_pawns(&mut rx), 1, "the click paths at once");
    assert_eq!(re_aim_ticks(&mut world, &mut rx, 36), vec![15, 25, 35]);
}

#[test]
fn a_re_aim_walks_toward_the_live_position() {
    let (mut world, mut rx, npc_oid) = attack_gremlin_on_tick(2000, 0);
    drain(&mut rx);
    advance_world(&mut world, 5);
    world.position_mut(npc_oid).y = 600;
    advance_world(&mut world, 4);
    let before_dest_y = world.comp::<Movement>(PLAYER_OID).0.dest_y;
    assert_eq!(before_dest_y, 0, "tick 9: still the click's walk");
    advance_world(&mut world, 1);
    let after_dest_y = world.comp::<Movement>(PLAYER_OID).0.dest_y;
    assert!(
        after_dest_y > 500,
        "tick 10 re-aims at y 600 (got {after_dest_y})"
    );
}

#[test]
fn an_ended_walk_waits_for_the_next_follow_task_run() {
    let (mut world, mut rx, _npc_oid) = attack_gremlin_on_tick(1000, 0);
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

#[test]
fn an_ended_walk_inside_the_slack_engages_off_the_grid() {
    let (mut world, mut rx, npc_oid) = attack_gremlin_on_tick(100, 0);
    advance_world(&mut world, 2);
    assert!(!world.tick.is_multiple_of(5));
    drain(&mut rx);
    crate::game_loop::space::position::stop_movement(&mut world, PLAYER_OID);
    let px = world.position(PLAYER_OID).x;
    world.position_mut(npc_oid).x = px + 100;
    assert_think_swings(&mut world, &mut rx);
}
