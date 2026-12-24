//! Round 38 backlog, `useMagic`/`doCast` split
//! (`parity-audit-2026-12-24-round38-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::model::components::combat::{Casting, Intent};
use crate::model::components::space::{Movement, PathWait, Position};
use crate::network::server_packets::opcodes;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

/// Puts the walking caster at `x` with the walk over, as if it had arrived,
/// and runs the cast think there.
fn arrive_and_think(world: &mut World, oid: i32, x: i32) {
    world.objects.remove_component::<Movement>(&oid);
    world.objects.remove_component::<PathWait>(&oid);
    world.objects.get_component_mut::<Position>(&oid).unwrap().x = x;
    crate::game_loop::combat::player_cast_think(world, oid);
}

fn put_on_reuse(world: &mut World, oid: i32, skill_id: i32, level: i32) {
    let skill = world.data.skill_data.get(skill_id, level).unwrap().clone();
    crate::game_loop::skills::cast::add_time_stamp(world, oid, &skill, 30_000);
}

/// The walk's arrival is `doCast`, not `useMagic`: a skill that went on
/// reuse on the way is refused by `checkUseConditions`' `isSkillDisabled`
/// with a bare `ActionFailed` (and `doCast`'s own), not `useMagic`'s
/// remaining-time message.
#[test]
fn the_cast_arrival_refuses_a_reuse_without_use_magic_s_message() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_801;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(world.objects.has_component::<Intent>(&3001), "walks first");
    let level = crate::game_loop::skills::cast::known_skill_level(&world, 3001, 1177).unwrap();
    put_on_reuse(&mut world, 3001, 1177, level);
    drain(&mut a_rx);

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0, "no reuse message");
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// `stopCasting`'s `nextAction CAST` sets the CAST intention with the cast's
/// own skill and no `useMagic`: a skill the player never learned (a stance
/// variant is one) is cast again.
#[test]
fn a_next_action_cast_recasts_without_use_magic() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_802;
    // 15484 (Lightning, `nextAction CAST`) is in the real skill table only.
    world.data.skill_data = crate::data::dist::skills_owned();
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 300);
    assert!(crate::game_loop::skills::cast::known_skill_level(&world, 3001, 15484).is_none());

    crate::game_loop::skills::cast::resume_action_after_cast_for_test(
        &mut world, 3001, npc_oid, 15484, 1, false,
    );

    assert!(
        world
            .objects
            .get_component::<Casting>(&3001)
            .is_some_and(|c| c.0.skill_id == 15484 && c.0.target_object_id == npc_oid)
    );
}

/// The `nextAction CAST` re-entry out of range walks with the cast's skill
/// held in the intention, and the arrival's `doCast` casts it.
#[test]
fn a_next_action_cast_out_of_range_walks_then_casts() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_803;
    // 15484 (Lightning, `nextAction CAST`) is in the real skill table only.
    world.data.skill_data = crate::data::dist::skills_owned();
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 1_200);

    crate::game_loop::skills::cast::resume_action_after_cast_for_test(
        &mut world, 3001, npc_oid, 15484, 1, false,
    );
    assert!(matches!(
        world.objects.get_component::<Intent>(&3001),
        Some(Intent(crate::model::PlayerIntent::Cast {
            skill_id: 15484,
            skill_level: 1,
            ..
        }))
    ));

    arrive_and_think(&mut world, 3001, 700);

    assert!(
        world
            .objects
            .get_component::<Casting>(&3001)
            .is_some_and(|c| c.0.skill_id == 15484)
    );
}

/// A cast target that leaves the world mid-walk: the leg in flight is walked
/// out, then the arrival's `doCast` fails silently — `ActionFailed` and IDLE.
#[test]
fn a_cast_target_gone_mid_walk_is_walked_to_then_fails() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_804;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    assert!(crate::game_loop::space::position::is_moving(&world, 3001));
    crate::game_loop::npc::despawn_npc_by_oid(&mut world, npc_oid);
    assert!(crate::game_loop::space::position::maybe_position(&world, npc_oid).is_none());
    drain(&mut a_rx);

    crate::game_loop::combat::player_cast_think(&mut world, 3001);
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "the walk goes on"
    );
    assert_eq!(count(&drain(&mut a_rx), opcodes::ACTION_FAIL), 0);

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}
