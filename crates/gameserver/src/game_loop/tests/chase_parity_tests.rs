//! Test geometry: player range 20, radii 9 and 10, so melee reach is 39 with
//! slack band (39, 139]; skill 1177's cast reach is 619, band (619, 719].

use super::npc_tests::select;
use super::*;
use data::model::components::combat::{Immobilized, Intent};
use data::model::components::space::{Following, Movement};

fn spawn_gremlin(world: &mut World, npc_oid: i32, x: i32) {
    spawn_gremlin_at(world, npc_oid, x, 0);
}

fn spawn_gremlin_at(world: &mut World, npc_oid: i32, x: i32, z: i32) {
    spawn_monster_at(world, npc_oid, (x, 0, z), 5000);
}

fn x_of(world: &World, object_id: i32) -> i32 {
    world.position(object_id).x
}

pub(crate) fn swung(rx: &mut UnboundedReceiver<bytes::Bytes>) -> bool {
    drain(rx)
        .iter()
        .any(|p| p[0] == server_packets::opcodes::ATTACK)
}

#[track_caller]
pub(super) fn assert_think_swings(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) {
    for _ in 0..4 {
        world.force_rolls([0, 0, 0, 99, 10]);
    }
    combat::player_combat_tick(world);
    assert!(swung(rx));
}

fn attack_gremlin_at(x: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    attack_gremlin_on_tick(x, 0)
}

pub(super) fn attack_gremlin_on_tick(
    x: i32,
    click_tick: u64,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    attack_gremlin_after(x, 0, |world, _| world.tick = click_tick)
}

fn attack_gremlin_after(
    x: i32,
    z: i32,
    prepare: impl FnOnce(&mut World, i32),
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 21;
    spawn_gremlin_at(&mut world, npc_oid, x, z);
    prepare(&mut world, npc_oid);
    select(&mut world, &mut rx, npc_oid);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    (world, rx, npc_oid)
}

fn hold_a_bow(world: &mut World) {
    world.comp_mut::<CombatStats>(3001).atk_range = 500;
}

fn distance_at_first_swing(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
) -> i32 {
    for _ in 0..200 {
        if swung(rx) {
            return x_of(world, npc_oid) - x_of(world, 3001);
        }
        advance_world(world, 1);
    }
    panic!("no swing within 200 ticks");
}

/// The engage slack is read only when a walk ends or at the 2 s revalidate, so
/// a standing target is walked up to 15 from its centre.
#[test]
fn a_standing_target_is_walked_up_to_before_the_first_swing() {
    for start in [45, 100, 138, 150, 200] {
        let (mut world, mut rx, npc_oid) = attack_gremlin_at(start);
        assert!(!swung(&mut rx), "{start}: no swing from outside reach");
        let distance = distance_at_first_swing(&mut world, &mut rx, npc_oid);
        assert!(distance <= 39, "{start}: swung {distance} away");
    }
}

#[test]
fn a_walking_follower_never_gets_the_slack() {
    let (mut world, mut rx, npc_oid) = attack_gremlin_at(100);
    let following = |world: &World| world.objects.get_component::<Following>(&3001).copied();
    assert_eq!(
        following(&world),
        Some(Following {
            target_object_id: npc_oid,
            offset: 20,
        }),
        "startFollow registered at the plain attack range (target is standing still)"
    );
    drain(&mut rx);

    combat::player_combat_tick(&mut world);
    assert!(!swung(&mut rx), "the next think");
    assert!(following(&world).is_some(), "the next think");

    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    assert!(!swung(&mut rx), "a repeated click");
    assert!(following(&world).is_some(), "a repeated click");
}

#[test]
fn an_ended_walk_engages_inside_the_100_unit_slack() {
    let (mut world, mut rx, _npc_oid) = attack_gremlin_at(100);
    drain(&mut rx);
    crate::game_loop::space::position::stop_movement(&mut world, 3001);
    assert_think_swings(&mut world, &mut rx);
    assert!(
        world.objects.get_component::<Following>(&3001).is_none(),
        "engaging calls stopFollow, so the next think starts from the strict gate again"
    );
}

#[test]
fn the_slack_stops_at_100_units() {
    let (mut world, mut rx, _npc_oid) = attack_gremlin_at(400);
    drain(&mut rx);
    crate::game_loop::space::position::stop_movement(&mut world, 3001);
    combat::player_combat_tick(&mut world);
    assert!(!swung(&mut rx));
    assert!(world.objects.get_component::<Following>(&3001).is_some());
    assert!(world.objects.get_component::<Movement>(&3001).is_some());
}

/// A leg longer than 3 s is revalidated 2 s in; between think moments nothing
/// reads the engage gate.
#[test]
fn a_long_leg_is_revalidated_two_seconds_in_and_not_before() {
    let (mut world, mut rx, npc_oid) = attack_gremlin_at(1000);
    assert!(world.comp::<Movement>(3001).0.total_ticks > 30);
    drain(&mut rx);
    let step_near = |world: &mut World| {
        let near = x_of(world, 3001) + 110;
        world.position_mut(npc_oid).x = near;
    };

    advance_world(&mut world, 12);
    step_near(&mut world);
    advance_world(&mut world, 1);
    assert!(!swung(&mut rx), "1.3 s: no think is due");
    assert!(world.objects.get_component::<Following>(&3001).is_some());
    world.position_mut(npc_oid).x = 1000;

    advance_world(&mut world, 6);
    assert!(!swung(&mut rx), "nothing reads the gate before 2 s");
    step_near(&mut world);
    for _ in 0..4 {
        world.force_rolls([0, 0, 0, 99, 10]);
    }
    advance_world(&mut world, 1);
    assert!(swung(&mut rx), "the 2 s revalidate engages inside the band");
    let distance = x_of(&world, npc_oid) - x_of(&world, 3001);
    assert!(distance > 39 && distance <= 139, "engaged at {distance}");
}

#[test]
fn a_fleeing_target_is_caught_inside_the_slack() {
    let (mut world, mut rx, npc_oid) = attack_gremlin_after(300, 0, |world, npc_oid| {
        set_walking(world, npc_oid, 300, 1500, 200);
    });
    let distance = distance_at_first_swing(&mut world, &mut rx, npc_oid);
    assert!(distance <= 139, "swung {distance} away");
}

/// A moving pawn's offset is cut by 100 (floored at 5), so the chase aims past
/// the reach point and converges on a runner.
#[test]
fn a_moving_pawn_is_chased_100_units_deeper() {
    fn chase_destination(target_moving: bool) -> i32 {
        let (world, _rx, _npc_oid) = attack_gremlin_after(1000, 0, |world, npc_oid| {
            hold_a_bow(world);
            if target_moving {
                set_walking(world, npc_oid, 1000, 3000, 200);
            }
        });
        move_of(&world, 3001).dest_x
    }

    let standing = chase_destination(false);
    let running = chase_destination(true);
    assert_eq!(
        running - standing,
        100,
        "a moving pawn is chased to `offset - 100`, so the walk actually catches it \
         (standing {standing}, running {running})"
    );
}

#[test]
fn a_rooted_attacker_gives_up_instead_of_walking() {
    // Immobilized blocks movement only, so the click still goes through.
    let (world, mut rx, _npc_oid) = attack_gremlin_after(400, 0, |world, _| {
        world.objects.add_components(&3001, Immobilized);
    });

    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MOVE_TO_PAWN),
        "a rooted player does not walk"
    );
    assert!(
        world.objects.get_component::<Movement>(&3001).is_none(),
        "and no server-side path is laid down either"
    );
    assert!(
        world.objects.get_component::<Intent>(&3001).is_none(),
        "AI_INTENTION_ATTACK becomes AI_INTENTION_IDLE"
    );
    assert!(
        world.objects.get_component::<Following>(&3001).is_none(),
        "no follow survives the abandoned intention"
    );
}

#[test]
fn a_rooted_caster_keeps_waiting_where_an_attacker_gives_up() {
    let (mut world, mut rx) = with_caster(combat_test_world().0, 3001);
    let npc_oid = NPC_OID + 25;
    spawn_gremlin(&mut world, npc_oid, 1500);
    world.objects.add_components(&3001, Immobilized);

    select(&mut world, &mut rx, npc_oid);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    drain(&mut rx);
    combat::player_combat_tick(&mut world);
    drain(&mut rx);

    assert!(
        world.objects.get_component::<Movement>(&3001).is_none(),
        "a rooted caster does not walk into range"
    );
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&3001),
            Some(Intent(data::model::PlayerIntent::Cast { .. }))
        ),
        "but the CAST intention survives — Java only flips ATTACK to IDLE here"
    );
}

/// A ground item is not a creature: the pick-up walk never follows and gets no
/// moving-target slack.
#[test]
fn a_pickup_walk_never_follows_and_so_never_gets_the_slack() {
    let (mut world, mut rx) = with_caster(combat_test_world().0, 3001);
    let item_oid = drop_on_ground(&mut world, 57, 5, (100, 0, 0));

    combat::start_pickup_intent(&mut world, 3001, item_oid);
    drain(&mut rx);
    assert!(
        world.objects.get_component::<Following>(&3001).is_none(),
        "`moveToPawn` branch, not `startFollow` — an item is no Creature"
    );

    combat::player_combat_tick(&mut world);
    drain(&mut rx);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&3001),
            Some(Intent(model::PlayerIntent::PickUp { .. }))
        ),
        "no slack for a non-creature pawn: still walking, item not yet lifted"
    );
}

/// The walk and `MoveToPawn` use the raw offset, ending `offset - 5` from the
/// pawn's centre; collision radii belong to the range test only.
#[test]
fn the_walk_destination_and_packet_carry_the_raw_offset() {
    let (world, mut rx, _npc_oid) = attack_gremlin_after(1000, 0, |world, _| hold_a_bow(world));

    assert_eq!(
        move_of(&world, 3001).dest_x,
        505,
        "walk ends 495 = offset - 5 from the pawn's centre, not 514 = offset + radii - 5"
    );

    let pkts = drain(&mut rx);
    assert_eq!(
        i32_at(packet_of(&pkts, server_packets::opcodes::MOVE_TO_PAWN), 9),
        500,
        "`new MoveToPawn(actor, pawn, offset)` sends the raw offset, not offset + radii"
    );
}

/// The height difference is taken off the walk offset (floored at 5).
#[test]
fn a_height_difference_shortens_the_walk_offset() {
    fn destination(target_z: i32) -> i32 {
        let (world, _rx, _npc_oid) =
            attack_gremlin_after(1000, target_z, |world, _| hold_a_bow(world));
        move_of(&world, 3001).dest_x
    }

    assert_eq!(destination(0), 505, "level ground: offset 500");
    assert_eq!(
        destination(300),
        805,
        "300 units up: offset 500 - 300 = 200, so the walk ends 195 out"
    );
}

#[test]
fn a_follow_gives_up_only_past_3000_units() {
    for (distance, chases) in [(2500, true), (4000, false)] {
        let (world, mut rx, _npc_oid) = attack_gremlin_at(distance);
        assert_eq!(
            drain_count(&mut rx, server_packets::opcodes::MOVE_TO_PAWN) > 0,
            chases,
            "{distance}: MoveToPawn"
        );
        assert_eq!(
            world.objects.has_component::<Movement>(&3001),
            chases,
            "{distance}: the server-side path"
        );
        assert_eq!(
            matches!(
                world.objects.get_component::<Intent>(&3001),
                Some(Intent(model::PlayerIntent::Attack { .. }))
            ),
            chases,
            "{distance}: the ATTACK intention"
        );
        assert_eq!(
            world.objects.has_component::<Intent>(&3001),
            chases,
            "{distance}: AI_INTENTION_IDLE past the limit"
        );
        assert_eq!(
            world.objects.has_component::<Following>(&3001),
            chases,
            "{distance}: the follow"
        );
    }
}

/// A shift-cast refusal measures the cast range without collision radii, unlike
/// the walk gate.
#[test]
fn a_shift_cast_refuses_without_collision_radii() {
    fn cast(shift: bool) -> (bool, bool, Vec<Vec<u8>>) {
        let (mut world, mut rx) = with_caster(combat_test_world().0, 3001);
        let npc_oid = NPC_OID + 31;
        // 610 is outside the bare cast range of 600 but inside 600 + 9 + 10 =
        // 619.
        spawn_gremlin(&mut world, npc_oid, 610);
        select(&mut world, &mut rx, npc_oid);

        let body = if shift {
            magic_skill_use_body_shift(1177, false)
        } else {
            magic_skill_use_body(1177, false)
        };
        handle_request_magic_skill_use(&mut world, 1, &body);
        let casting = world.objects.has_component::<Casting>(&3001);
        let walking = world.objects.has_component::<Movement>(&3001);
        (casting, walking, drain(&mut rx))
    }

    let (casting, _, packets) = cast(true);
    assert!(!casting, "shift-cast refused: 610 > castRange 600");
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED),
        "with SM 748"
    );

    let (casting, walking, _) = cast(false);
    assert!(
        casting,
        "a plain click at the same 610 units casts — the walk gate adds the radii"
    );
    assert!(!walking, "and does not need to move first");
}
