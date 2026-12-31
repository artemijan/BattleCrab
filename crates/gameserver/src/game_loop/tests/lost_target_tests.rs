use super::shift_click_tests::target_of;
use super::*;
use crate::game_loop::items::ground_items::DropSource;
use crate::game_loop::npc::death::despawn_npc_by_oid;
use crate::game_loop::space::position;
use data::model::PlayerIntent;
use data::model::components::combat::{AiTarget, CastTargetLastSeen, Casting, MoveToIntent};
use data::model::components::space::{Following, PathWait, Position, RegionCell};
use network::server_packets::{opcodes, sm_ids};

const ME: i32 = 4301;
/// Region cells are 2048 wide: the holder is in cell 0, the NPC in cell 2 (not
/// adjacent) and 2053 away, inside the follow's 3000; `NEAR` in cell 1 is
/// adjacent to both.
const HOLDER_X: i32 = 2_047;
const NEAR_X: i32 = 3_000;
const NPC_X: i32 = 4_100;
const NEAR: i32 = 4302;

fn hold(world: &mut World, intent: PlayerIntent, target: i32) {
    world.objects.add_components(&ME, Intent(intent));
    world.objects.add_components(&ME, AiTarget(target));
}

fn kept_at(world: &World, target: i32, x: i32) -> bool {
    world
        .objects
        .get_component::<CastTargetLastSeen>(&ME)
        .is_some_and(|s| s.target_object_id == target && s.x == x)
}

fn cast_intent_at(world: &World, oid: i32, target: i32) -> bool {
    world.comp_is::<Intent>(oid, |i| {
        matches!(i.0, PlayerIntent::Cast { target_object_id, .. } if target_object_id == target)
    })
}

fn next_follow_pass(world: &mut World) {
    let period = data::model::ticks::ms_to_ticks(combat::NORMAL_FOLLOW_PERIOD_MS);
    world.tick = (world.tick / period + 1) * period;
    combat::player_combat_tick(world);
}

fn arrive_and_think_on_the_grid(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    x: i32,
) -> Vec<Vec<u8>> {
    position::stop_movement(world, ME);
    world.position_mut(ME).x = x;
    drain(rx);
    world.tick = (world.tick / 5 + 1) * 5;
    combat::player_combat_tick(world);
    drain(rx)
}

#[test]
fn a_dead_attack_target_stops_the_chase() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 93_601, "Folk", 900, 900, 0, 0);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    world.objects.add_components(
        &ME,
        Following {
            target_object_id: NPC_OID,
            offset: 0,
        },
    );
    let seq = world.next_path_seq();
    world.objects.add_components(&ME, PathWait { seq });
    world.vitals_mut(NPC_OID).dead = true;

    combat::player_combat_tick(&mut world);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
    assert!(!world.objects.has_component::<PathWait>(&ME));
}

#[test]
fn a_despawned_attack_target_is_forgotten() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 93_601, "Folk", 900, 900, 0, 0);
    world
        .objects
        .add_components(&NPC_OID, RegionCell((0, 0, 0)));
    world.objects.add_components(&ME, RegionCell((0, 0, 0)));
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    let seq = world.next_path_seq();
    world.objects.add_components(&ME, PathWait { seq });

    despawn_npc_by_oid(&mut world, NPC_OID);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<PathWait>(&ME));
}

#[test]
fn only_an_ordered_walk_survives_the_ai_targets_forget() {
    for (label, ordered) in [("ordered", true), ("under IDLE", false)] {
        let (mut world, _db, _l) = combat_test_world();
        let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
        let npc_oid = NPC_OID + 4_104;
        spawn_targeted_monster(&mut world, &mut rx, npc_oid, 200);
        world.objects.add_components(&ME, AiTarget(npc_oid));
        let cur = *world.position(ME);
        let to = (-500, 0, 0);
        if ordered {
            position::move_to::intention_move_to(&mut world, 1, ME, cur, to);
        } else {
            position::move_to::start_move(&mut world, 1, ME, cur, to, None);
        }
        assert!(position::is_moving(&world, ME), "{label}: on its way");
        let move_to = |world: &World| world.objects.has_component::<MoveToIntent>(&ME);
        assert_eq!(move_to(&world), ordered, "{label}: MOVE_TO");

        despawn_npc_by_oid(&mut world, npc_oid);

        assert_eq!(
            position::is_moving(&world, ME),
            ordered,
            "{label}: walks on"
        );
        assert_eq!(move_to(&world), ordered, "{label}: MOVE_TO after");
        assert!(!world.objects.has_component::<AiTarget>(&ME), "{label}");
    }
}

#[test]
fn a_follow_given_up_stops_the_walk() {
    for (label, gone) in [("past 3000", false), ("gone", true)] {
        let (mut world, _db, _l) = combat_test_world();
        let _a_rx = ingame_caster(&mut world, 1, ME, 0, 0);
        let _b_rx = ingame_caster(&mut world, 2, NEAR, 1_000, 0);
        combat::start_follow_intent(&mut world, ME, NEAR);
        assert!(position::is_moving(&world, ME), "{label}: follows");

        if gone {
            world.objects.remove_component::<Position>(&NEAR);
        } else {
            world.position_mut(NEAR).x = 6_000;
        }
        next_follow_pass(&mut world);

        assert!(!world.objects.has_component::<Intent>(&ME), "{label}: IDLE");
        assert!(!position::is_moving(&world, ME), "{label}: stands");
    }
}

fn one_out_of_view(
    npc_oid: i32,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let near_rx = ingame_caster(&mut world, 2, NEAR, NEAR_X, 0);
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    (world, rx, near_rx)
}

#[test]
fn a_despawn_releases_only_the_selections_around_it() {
    let npc_oid = NPC_OID + 4_401;
    let (mut world, _rx, mut near_rx) = one_out_of_view(npc_oid);
    world
        .objects
        .add_components(&NEAR, TargetRef(Some(npc_oid)));
    assert_eq!(target_of(&world, ME), Some(npc_oid));
    drain(&mut near_rx);

    despawn_npc_by_oid(&mut world, npc_oid);

    assert_eq!(target_of(&world, ME), Some(npc_oid), "out of view: kept");
    assert_eq!(target_of(&world, NEAR), None, "around: released");
    assert_eq!(drain_count(&mut near_rx, opcodes::TARGET_UNSELECTED), 1);
}

#[test]
fn a_despawned_npc_is_forgotten_only_by_casters_in_view() {
    let npc_oid = NPC_OID + 4_201;
    let (mut world, mut a_rx, mut b_rx) = one_out_of_view(npc_oid);
    handle_action(&mut world, 2, &action_body(npc_oid, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    handle_request_magic_skill_use(&mut world, 2, &magic_skill_use_body(1177, false));
    assert!(cast_intent_at(&world, ME, npc_oid));
    assert!(cast_intent_at(&world, NEAR, npc_oid));
    drain(&mut a_rx);
    drain(&mut b_rx);

    despawn_npc_by_oid(&mut world, npc_oid);

    assert!(cast_intent_at(&world, ME, npc_oid));
    assert!(kept_at(&world, npc_oid, NPC_X));
    assert!(!world.objects.has_component::<Intent>(&NEAR));
    assert!(!world.objects.has_component::<AiTarget>(&NEAR));

    combat::player_cast_think(&mut world, ME);
    assert!(cast_intent_at(&world, ME, npc_oid));
    assert!(position::is_moving(&world, ME));
}

#[test]
fn an_order_on_an_npc_deleted_out_of_view_is_refused_at_its_last_spot() {
    let target_object_id = NPC_OID + 4_301;
    for (label, intent, arrival_x) in [
        (
            "attack",
            PlayerIntent::Attack { target_object_id },
            NPC_X - 40,
        ),
        (
            "interact",
            PlayerIntent::Interact { target_object_id },
            NPC_X - 20,
        ),
    ] {
        let (mut world, _db, _l) = combat_test_world();
        let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
        spawn_targeted_monster(&mut world, &mut rx, target_object_id, NPC_X);
        hold(&mut world, intent, target_object_id);

        despawn_npc_by_oid(&mut world, target_object_id);

        assert!(world.objects.has_component::<Intent>(&ME), "{label}: kept");
        assert!(world.objects.has_component::<AiTarget>(&ME), "{label}");
        assert!(kept_at(&world, target_object_id, NPC_X), "{label}");
        combat::player_combat_tick(&mut world);
        assert!(position::is_moving(&world, ME), "{label}: walks on");

        let pkts = arrive_and_think_on_the_grid(&mut world, &mut rx, arrival_x);
        assert!(!world.objects.has_component::<Intent>(&ME), "{label}: IDLE");
        assert_eq!(count_opcode(&pkts, opcodes::ACTION_FAIL), 1, "{label}");
    }
}

#[test]
fn an_out_of_view_attacker_of_a_dead_npc_forgets_it() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_302;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    hold(
        &mut world,
        PlayerIntent::Attack {
            target_object_id: npc_oid,
        },
        npc_oid,
    );
    world.vitals_mut(npc_oid).dead = true;

    despawn_npc_by_oid(&mut world, npc_oid);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<AiTarget>(&ME));
}

#[test]
fn an_out_of_view_follower_walks_on_to_the_last_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_303;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    combat::start_follow_intent(&mut world, ME, npc_oid);
    assert!(position::is_moving(&world, ME));

    despawn_npc_by_oid(&mut world, npc_oid);
    assert!(kept_at(&world, npc_oid, NPC_X));

    position::stop_movement(&mut world, ME);
    next_follow_pass(&mut world);
    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(PlayerIntent::Follow { target_object_id })) if *target_object_id == npc_oid
    ));
    assert!(position::is_moving(&world, ME));
}

#[test]
fn an_out_of_view_picker_is_refused_at_the_item_s_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let item_oid = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        1,
        0,
        NPC_X,
        0,
        0,
        0,
        DropSource::Npc,
    );
    hold(
        &mut world,
        PlayerIntent::PickUp {
            item_object_id: item_oid,
        },
        item_oid,
    );

    let region = position::region_cell_of(&world, item_oid)
        .unwrap_or_else(|| data::model::region::region_of(NPC_X, 0, 0));
    crate::game_loop::items::ground_items::despawn_ground_item(&mut world, item_oid, region);
    assert!(kept_at(&world, item_oid, NPC_X));
    combat::player_combat_tick(&mut world);
    assert!(position::is_moving(&world, ME));

    let pkts = arrive_and_think_on_the_grid(&mut world, &mut rx, NPC_X - 20);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert_eq!(count_opcode(&pkts, opcodes::ACTION_FAIL), 2);
    assert_eq!(count_opcode(&pkts, opcodes::STOP_MOVE), 1);
}

#[test]
fn an_out_of_view_running_cast_is_stopped_by_its_launch() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_305;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    world.position_mut(ME).x = NPC_X - 300;
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    let seq = world.comp::<Casting>(ME).0.seq;
    world.position_mut(ME).x = HOLDER_X;

    despawn_npc_by_oid(&mut world, npc_oid);
    assert!(world.objects.has_component::<Casting>(&ME));
    assert!(kept_at(&world, npc_oid, NPC_X));

    drain(&mut rx);
    cast::handle_skill_launch(&mut world, ME, seq);
    assert!(!world.objects.has_component::<Casting>(&ME));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED
    ));
}
