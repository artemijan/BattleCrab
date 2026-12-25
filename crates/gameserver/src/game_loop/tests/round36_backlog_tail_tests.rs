//! Round 36 backlog, intention tail
//! (`parity-audit-2026-12-24-round36-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::melee_variants_tests::{ATTACKER, CID, SWORD_ID, equip, melee_world};
use super::*;
use data::model::PlayerIntent;
use data::model::components::combat::{AttackDormant, Intent};
use data::model::components::space::{Following, PathWait, Position, RegionCell};
use network::server_packets::opcodes;

const ME: i32 = 36_101;
const FOLK: i32 = NPC_OID + 3_601;
const FOLK_ID: i32 = 93_601;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

fn cannot_move_body(x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

fn walking(world: &mut World, oid: i32) {
    let seq = world.next_path_seq();
    world.objects.add_components(&oid, PathWait { seq });
}

fn xy(world: &World, oid: i32) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&oid).unwrap();
    (p.x, p.y)
}

/// `onActionArrivedBlocked` on a plain walk (MOVE_TO): the player's IDLE stops
/// it at the server's position, and the client's reported point is never
/// applied — one `StopMove`, from where the server has the player.
#[test]
fn a_blocked_plain_walk_stops_at_the_server_position() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    walking(&mut world, ME);
    // The walk a move click ordered (`setIntention(MOVE_TO)`).
    world
        .objects
        .add_components(&ME, data::model::components::combat::MoveToIntent);
    drain(&mut rx);

    crate::game_loop::space::position::move_to::handle_cannot_move_anymore(
        &mut world,
        1,
        &cannot_move_body(500, 500, 0, 0),
    );

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(xy(&world, ME), (0, 0));
    assert_eq!(count(&drain(&mut rx), opcodes::STOP_MOVE), 1);
}

/// A blocked attack chase keeps its intention (only MOVE_TO and CAST go), so
/// `clientStopMoving(location)` lands the player on the client's point.
#[test]
fn a_blocked_attack_chase_lands_on_the_client_point() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 900, 900, 0, 0);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: FOLK,
        }),
    );
    walking(&mut world, ME);
    drain(&mut rx);

    crate::game_loop::space::position::move_to::handle_cannot_move_anymore(
        &mut world,
        1,
        &cannot_move_body(500, 500, 0, 0),
    );

    assert!(world.objects.has_component::<Intent>(&ME));
    assert_eq!(xy(&world, ME), (500, 500));
    assert_eq!(count(&drain(&mut rx), opcodes::STOP_MOVE), 1);
}

/// `checkTargetLostOrDead` is `setIntention(ACTIVE)`: a player chasing a
/// target that died goes IDLE — the chase's follow and walk stop as well.
#[test]
fn a_dead_attack_target_stops_the_chase() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 900, 900, 0, 0);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: FOLK,
        }),
    );
    world.objects.add_components(
        &ME,
        Following {
            target_object_id: FOLK,
            offset: 0,
        },
    );
    walking(&mut world, ME);
    world
        .objects
        .get_component_mut::<Vitals>(&FOLK)
        .unwrap()
        .dead = true;

    crate::game_loop::combat::player_combat_tick(&mut world);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
    assert!(!world.objects.has_component::<PathWait>(&ME));
}

/// `onActionForgetObject`: an NPC leaving the world while a player's AI holds
/// it sets the player IDLE right then.
#[test]
fn a_despawned_attack_target_is_forgotten() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 900, 900, 0, 0);
    world.objects.add_components(&FOLK, RegionCell((0, 0, 0)));
    // In view: since round 43 only the NPC's surrounding regions forget it.
    world.objects.add_components(&ME, RegionCell((0, 0, 0)));
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: FOLK,
        }),
    );
    walking(&mut world, ME);

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, FOLK);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<PathWait>(&ME));
}

/// `teleToLocation`'s `setIntention(ACTIVE)` is IDLE for a player, whose
/// `stopFollow` ends a follow (it only lost its intention before).
#[test]
fn a_teleport_stops_a_follow() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 300, 300, 0, 0);
    world.objects.add_components(
        &ME,
        Following {
            target_object_id: FOLK,
            offset: 0,
        },
    );
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Follow {
            target_object_id: FOLK,
        }),
    );

    crate::game_loop::combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
}

/// A cast refused inside `SkillCaster.castSkill` (here for MP) is `doCast`'s
/// failed cast: `checkUseConditions`' `ActionFailed`, `doCast`'s own, and
/// `setIntention(ACTIVE)` — the follow it interrupted is over.
#[test]
fn a_cast_refused_for_mp_goes_idle() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    world.objects.add_components(
        &3001,
        Following {
            target_object_id: 3002,
            offset: 0,
        },
    );
    world.objects.add_components(
        &3001,
        Intent(PlayerIntent::Follow {
            target_object_id: 3002,
        }),
    );
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_mp = 0.0;
    drain(&mut a_rx);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));

    let pkts = drain(&mut a_rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::NOT_ENOUGH_MP]
    );
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Following>(&3001));
}

/// `doAutoAttack`'s non-attack weapon refusal keeps the ATTACK intention, and
/// Java's AI thinks again only on its next event: no message every tick, and
/// a second click on the same target is the bare `ActionFailed`.
#[test]
fn a_non_attack_weapon_keeps_the_attack_dormant() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, false, false, None);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    crate::game_loop::combat::start_attack_intent(&mut world, CID, ATTACKER, NPC_OID);
    // The click walks into reach first; the refusal comes at the swing.
    let mut msgs = Vec::new();
    for _ in 0..30 {
        msgs.extend(ids_after_opcode(&drain(&mut out), opcodes::SYSTEM_MESSAGE));
        if !msgs.is_empty() {
            break;
        }
        advance_world(&mut world, 1);
    }
    assert_eq!(
        msgs,
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS]
    );
    assert!(matches!(
        world.objects.get_component::<Intent>(&ATTACKER).map(|i| i.0),
        Some(PlayerIntent::Attack { target_object_id }) if target_object_id == NPC_OID
    ));
    assert!(world.objects.has_component::<AttackDormant>(&ATTACKER));

    for _ in 0..5 {
        world.tick += 1;
        crate::game_loop::combat::player_combat_tick(&mut world);
    }
    assert!(ids_after_opcode(&drain(&mut out), opcodes::SYSTEM_MESSAGE).is_empty());

    crate::game_loop::combat::start_attack_intent(&mut world, CID, ATTACKER, NPC_OID);
    let pkts = drain(&mut out);
    assert!(ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE).is_empty());
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
}
