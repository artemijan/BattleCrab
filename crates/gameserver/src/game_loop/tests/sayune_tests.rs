use super::*;
use crate::game_loop::space::sayune;
use data::model::components::space::SayuneRequest;
use data::sayune_data::SayuneData;
use data::zone_data::{Zone, ZoneKind};
use network::client_packets::ex_opcodes as exop;

const PLAYER: i32 = 9801;
const CID: u32 = 1;
const AWAKENED: i32 = 148;

fn sayune_zone(map_id: i32) -> Zone {
    let mut zone = cuboid_zone(ZoneKind::Sayune, (-100, 100), (-100, 100));
    zone.sayune_map_id = map_id;
    (zone.territory.min_z, zone.territory.max_z) = (-100, 100);
    zone
}

fn sayune_world(map_id: i32, class_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.sayune = SayuneData::load_from(data::DIST_GAME).into();
    world.data.zone_data.insert(sayune_zone(map_id));
    world
        .data
        .categories
        .insert_for_test("SIXTH_CLASS_GROUP", &[AWAKENED]);
    let rx = ingame_player(&mut world, CID, PLAYER, 5000, 5000, 0);
    world.player_mut(PLAYER).class_id = class_id;
    (world, rx)
}

fn walk_to(world: &mut World, xyz: (i32, i32, i32)) {
    crate::game_loop::space::position::set_xyz(world, PLAYER, xyz);
    crate::game_loop::space::zones::revalidate_zone(world, PLAYER, true);
}

fn press_jump(world: &mut World) {
    sayune::handle_request_fly_move_start(world, CID);
}

fn fly(world: &mut World, location_id: i32) {
    sayune::handle_request_fly_move(world, CID, &location_id.to_le_bytes());
}

#[test]
fn entering_lights_the_jump_button_for_the_awakened_only() {
    let notify = server_packets::ex_notify_fly_move_start();

    let (mut world, mut rx) = sayune_world(12, AWAKENED);
    drain(&mut rx);
    walk_to(&mut world, (0, 0, 0));
    assert!(sayune::in_sayune_zone(&world, PLAYER));
    assert!(drain(&mut rx).contains(&notify));
    advance_ticks(&mut world, data::model::ticks::ms_to_ticks(1000));
    assert!(drain(&mut rx).contains(&notify), "re-sent a second later");

    walk_to(&mut world, (5000, 5000, 0));
    assert!(!sayune::in_sayune_zone(&world, PLAYER), "onExit clears it");
    advance_ticks(&mut world, data::model::ticks::ms_to_ticks(2000));
    assert!(!drain(&mut rx).contains(&notify), "and the task stops");

    let (mut world, mut rx) = sayune_world(12, 0);
    walk_to(&mut world, (0, 0, 0));
    assert!(!sayune::in_sayune_zone(&world, PLAYER));
    assert!(!drain(&mut rx).contains(&notify));

    let (mut world, _rx) = sayune_world(12, 0);
    world.cfg.custom_misc.free_jumps_for_all = true;
    walk_to(&mut world, (0, 0, 0));
    assert!(sayune::in_sayune_zone(&world, PLAYER));
}

#[test]
fn a_straight_path_hops_point_by_point_and_closes() {
    let (mut world, mut rx) = sayune_world(12, AWAKENED);
    walk_to(&mut world, (0, 0, 0));
    drain(&mut rx);
    let path = world.data.sayune.map(12).unwrap().inner.clone();

    press_jump(&mut world);
    let first = server_packets::ex_fly_move(
        PLAYER,
        server_packets::SAYUNE_ONE_WAY_LOC,
        12,
        &[(path[0].id, path[0].x, path[0].y, path[0].z)],
    );
    assert!(drain(&mut rx).contains(&first));
    assert_eq!(at(&world, PLAYER), path[0].xyz());

    for entry in &path[1..] {
        fly(&mut world, entry.id);
        assert_eq!(at(&world, PLAYER), entry.xyz());
    }
    assert!(world.objects.has_component::<SayuneRequest>(&PLAYER));
    fly(&mut world, 0);
    assert!(
        !world.objects.has_component::<SayuneRequest>(&PLAYER),
        "past the last point the request closes"
    );
}

#[test]
fn a_junction_offers_its_choices_and_follows_the_pick() {
    let (mut world, mut rx) = sayune_world(14, AWAKENED);
    walk_to(&mut world, (0, 0, 0));
    drain(&mut rx);
    let start = world.data.sayune.map(14).unwrap().inner[0].clone();

    press_jump(&mut world);
    let choices: Vec<(i32, i32, i32, i32)> =
        start.inner.iter().map(|e| (e.id, e.x, e.y, e.z)).collect();
    let offer = server_packets::ex_fly_move(PLAYER, server_packets::SAYUNE_START_LOC, 14, &choices);
    assert!(drain(&mut rx).contains(&offer));
    assert_eq!(
        at(&world, PLAYER),
        start.inner[0].xyz(),
        "Java lands on the first choice"
    );

    let arms = start.inner[2].clone();
    fly(&mut world, arms.id);
    assert_eq!(at(&world, PLAYER), arms.xyz());
    for entry in &arms.inner {
        fly(&mut world, entry.id);
        assert_eq!(at(&world, PLAYER), entry.xyz());
    }
    fly(&mut world, 0);
    assert!(!world.objects.has_component::<SayuneRequest>(&PLAYER));
}

#[track_caller]
fn assert_jump_refused(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, name: &str) {
    press_jump(world);
    assert!(
        !world.objects.has_component::<SayuneRequest>(&PLAYER),
        "{name}"
    );
    assert_eq!(count_system_messages(&drain(rx)), 1, "{name}");
}

#[test]
fn the_jump_is_refused_while_chaotic_or_busy() {
    let (mut world, mut rx) = sayune_world(12, AWAKENED);
    walk_to(&mut world, (0, 0, 0));
    drain(&mut rx);

    world.player_mut(PLAYER).reputation = -1;
    let chaotic = "YOU_CANNOT_USE_SAYUNE_WHILE_IN_A_CHAOTIC_STATE";
    assert_jump_refused(&mut world, &mut rx, chaotic);

    world.player_mut(PLAYER).reputation = 0;
    world.objects.add_components(
        &PLAYER,
        data::model::components::commerce::EnchantRequest::default(),
    );
    let busy = "SAYUNE_CANNOT_BE_USED_WHILE_TAKING_OTHER_ACTIONS";
    assert_jump_refused(&mut world, &mut rx, busy);
}

#[test]
fn the_sayune_client_packets_are_dispatched() {
    let (mut world, mut rx) = sayune_world(12, AWAKENED);
    walk_to(&mut world, (0, 0, 0));
    drain(&mut rx);
    let path = world.data.sayune.map(12).unwrap().inner.clone();

    send_ex(&mut world, CID, exop::REQUEST_FLY_MOVE_START, &[]);
    assert_eq!(at(&world, PLAYER), path[0].xyz());
    send_ex(
        &mut world,
        CID,
        exop::REQUEST_FLY_MOVE,
        &path[1].id.to_le_bytes(),
    );
    assert_eq!(at(&world, PLAYER), path[1].xyz());
}

#[test]
fn skills_are_refused_inside_a_sayune_zone() {
    let (mut world, ..) = cast_test_world();
    world.data.zone_data.insert(sayune_zone(12));
    world
        .data
        .categories
        .insert_for_test("SIXTH_CLASS_GROUP", &[AWAKENED]);
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 5000, 5000);
    world.player_mut(PLAYER).class_id = AWAKENED;
    crate::game_loop::combat::target::set_ref(&mut world, PLAYER, Some(PLAYER));
    let casting = |world: &World| {
        world
            .objects
            .has_component::<data::model::components::combat::Casting>(&PLAYER)
    };

    crate::game_loop::skills::cast::use_magic(&mut world, CID, PLAYER, 1068, false, false);
    assert!(casting(&world), "outside the zone the cast starts");
    crate::game_loop::skills::cast::stop_casting(&mut world, PLAYER);

    walk_to(&mut world, (0, 0, 0));
    drain(&mut rx);
    crate::game_loop::skills::cast::use_magic(&mut world, CID, PLAYER, 1068, false, false);
    assert!(!casting(&world), "inside it is refused");
    assert_eq!(count_system_messages(&drain(&mut rx)), 1);
}
