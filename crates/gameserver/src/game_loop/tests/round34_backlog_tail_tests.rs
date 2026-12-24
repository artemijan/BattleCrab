//! Round 34 backlog, talk-stop intention tail
//! (`parity-audit-2026-12-24-round34-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::game_loop::combat::target::interact_with_npc;
use crate::model::components::combat::{Intent, QueuedAction};
use crate::model::components::space::{Following, PathWait, RegionCell};
use crate::network::server_packets::opcodes;

const ME: i32 = 34_101;
const FOLK: i32 = NPC_OID + 3_401;
const FOLK_ID: i32 = 93_401;
const OTHER: i32 = NPC_OID + 3_402;

fn stop_moves(pkts: &[Vec<u8>]) -> usize {
    pkts.iter().filter(|p| p[0] == opcodes::STOP_MOVE).count()
}

/// The talk stop of a moving player is `setIntention(ACTIVE)`, which
/// `PlayerAI` turns into IDLE: the follow, the intention and the move held
/// back for later all go, not only the walk.
#[test]
fn talking_while_moving_goes_idle() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    add_test_npc(&mut world, OTHER, FOLK_ID, "Other", 400, 400, 0, 0);
    let seq = world.next_path_seq();
    world.objects.add_components(&ME, PathWait { seq });
    world.objects.add_components(
        &ME,
        Following {
            target_object_id: OTHER,
            offset: 0,
        },
    );
    world.objects.add_components(
        &ME,
        Intent(crate::model::PlayerIntent::Follow {
            target_object_id: OTHER,
        }),
    );
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 9, y: 9, z: 0 });
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}

/// A standing player is not sent to IDLE (`player.isMoving()` gates the
/// `setIntention(ACTIVE)`), so a move held back for later stays queued.
#[test]
fn talking_while_standing_keeps_the_queue() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 9, y: 9, z: 0 });
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert!(world.objects.has_component::<QueuedAction>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 0);
}

/// `doAutoAttack`'s "target outside the surrounding regions" refusal is
/// `setIntention(ACTIVE)` too: a player still walking stops (it only lost
/// its attack order before).
#[test]
fn a_swing_refused_for_the_region_stops_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    world.objects.add_components(&ME, RegionCell((0, 0, 0)));
    world.objects.add_components(&FOLK, RegionCell((5, 5, 0)));
    world.objects.add_components(
        &ME,
        Intent(crate::model::PlayerIntent::Attack {
            target_object_id: FOLK,
        }),
    );
    let seq = world.next_path_seq();
    world.objects.add_components(&ME, PathWait { seq });
    drain(&mut rx);

    crate::game_loop::combat::do_auto_attack(&mut world, ME, FOLK);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}
