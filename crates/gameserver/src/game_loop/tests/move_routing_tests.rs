//! Moves over the geodata: when a straight line is clamped, when it asks for
//! a route, and what a creature does while it walks one.

use super::geo_vertical_tests::observe_paths;
use super::skills_tests::fly::install_fence_region;
use super::*;
use crate::game_loop::scheduler::ScheduledTask;
use data::model::components::commerce::GroundItem;
use data::model::components::space::{MoveToPawnState, PathWait};
use data::model::movement::{GeoPath, MoveData};
use geo::worker::PathEvent;
use network::server_packets::opcodes;

const PLAYER: i32 = 8961;
const MOB: i32 = 9361;

fn player_at(world: &mut World, x: i32, y: i32) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, PLAYER, x, y, 0);
    let s = world.comp_mut::<Speeds>(PLAYER);
    s.run_spd = 100.0;
    s.running = true;
    rx
}

fn dest(world: &World, oid: i32) -> (i32, i32, i32) {
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&oid) else {
        panic!("no move");
    };
    (m.dest_x, m.dest_y, m.dest_z)
}

/// [`PLAYER`] at (8, 16008) sent to pick up an item at x 400, behind the
/// fence at x 160..176: the line is cut, so the chase asks for one route.
/// Returns the item, the request and the channel of the later ones.
fn pick_up_behind_the_fence(
    world: &mut World,
) -> (i32, PathRequest, std::sync::mpsc::Receiver<PathRequest>) {
    install_fence_region(world);
    let paths = observe_paths(world);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        world,
        57,
        5,
        0,
        400,
        16008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    combat::start_pickup_intent(world, PLAYER, item);
    let mut sent = requests(&paths);
    assert_eq!(sent.len(), 1, "the fence cut the line: one search");
    (item, sent.remove(0), paths)
}

/// The path worker's answer to [`PLAYER`]'s search in flight.
fn answer_path(world: &mut World, to: (i32, i32, i32), path: Option<Vec<(i32, i32, i32)>>) {
    let seq = world.comp::<PathWait>(PLAYER).seq;
    handle_path_result(
        world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: PLAYER,
            to,
            path,
        },
    );
}

/// The way round the fence, ending at the requested point.
fn route_to(to: (i32, i32, i32)) -> Option<Vec<(i32, i32, i32)>> {
    Some(vec![(8, 16200, 0), (390, 16200, 0), to])
}

/// `disregardingGeodata = region == null || !region.areNeighborsActive()`:
/// with no player near, a mob walks straight through the fence's line
/// without a clamp or a search; with one near, the clamp cuts the walk and
/// it asks for a path.
#[test]
fn an_npc_in_an_inactive_region_moves_off_the_geodata() {
    let (mut world, ..) = test_world();
    install_fence_region(&mut world);
    let paths = observe_paths(&mut world);
    add_test_npc(&mut world, MOB, 99_361, "Monster", 20, 8, 16008, 0);

    ai::move_npc_to(&mut world, MOB, 400, 16008, 0);
    assert_eq!(dest(&world, MOB), (400, 16008, 0));
    assert!(requests(&paths).is_empty());

    world.objects.remove_component::<Movement>(&MOB);
    let _rx = player_at(&mut world, 8, 16008);
    ai::move_npc_to(&mut world, MOB, 400, 16008, 0);
    assert!(world.objects.get_component::<Movement>(&MOB).is_none());
    assert!(world.objects.has_component::<PathWait>(&MOB));
    assert_eq!(requests(&paths).len(), 1);
}

/// `PATHFINDING > 0 && !(this instanceof FriendlyNpc)`: a `FriendlyNpc`
/// skips the clamp and the search.
#[test]
fn a_friendly_npc_moves_off_the_geodata() {
    let (mut world, ..) = test_world();
    install_fence_region(&mut world);
    let paths = observe_paths(&mut world);
    let _rx = player_at(&mut world, 8, 16008);
    add_test_npc(&mut world, MOB, 99_362, "FriendlyNpc", 20, 8, 16008, 0);

    ai::move_npc_to(&mut world, MOB, 400, 16008, 0);

    assert_eq!(dest(&world, MOB), (400, 16008, 0));
    assert!(requests(&paths).is_empty());
}

/// `directMove`: the player attack chase is clamped by `getValidLocation`
/// and never searches.
#[test]
fn the_player_attack_chase_is_clamped() {
    let (mut world, ..) = test_world();
    install_fence_region(&mut world);
    let paths = observe_paths(&mut world);
    let _rx = player_at(&mut world, 8, 16008);
    add_test_npc(&mut world, MOB, 99_363, "Monster", 20, 400, 16008, 0);

    combat::start_attack_intent(&mut world, 1, PLAYER, MOB);

    let (x, y, _) = dest(&world, PLAYER);
    assert!(x > 8 && x < 160, "stopped short of the fence at {x}");
    assert_eq!(y, 16008);
    assert!(requests(&paths).is_empty());
    assert!(!world.objects.has_component::<PathWait>(&PLAYER));
}

/// A non-attack chase (here a pick-up) searches when the clamp cuts it, one
/// request at a time; with no path it goes straight up to the fence and
/// announces `MoveToPawn` with its offset.
#[test]
fn a_pick_up_chase_searches_and_goes_straight_without_a_path() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 8, 16008);
    let (item, sent, paths) = pick_up_behind_the_fence(&mut world);
    assert!(sent.playable && !sent.attackable);
    assert!(sent.to.0 > 300);
    combat::player_combat_tick(&mut world);
    assert!(requests(&paths).is_empty(), "one search in flight");

    drain(&mut rx);
    answer_path(&mut world, sent.to, None);

    let (x, _, _) = dest(&world, PLAYER);
    assert!(x > 8 && x < 160, "verified short of the fence at {x}");
    let pawn = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == opcodes::MOVE_TO_PAWN)
        .expect("MoveToPawn");
    assert_eq!(i32_at(&pawn, 5), item);
    assert_eq!(i32_at(&pawn, 9), 36);
}

/// A chase that gets a route walks it on `MoveToLocation` and zeroes
/// `_clientMovingToPawnOffset`. It does not re-aim on the per-tick think once
/// the 2 s window is over: no `ActionFailed` for the route's own cell. The
/// 2 s `ARRIVED_REVALIDATE` is a think moment, and that re-aim answers
/// `ActionFailed` as Java's does.
#[test]
fn a_routed_pick_up_chase_re_aims_only_on_the_revalidate() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 8, 16008);
    let (_, sent, _paths) = pick_up_behind_the_fence(&mut world);
    answer_path(&mut world, sent.to, route_to(sent.to));

    let m = &world.comp::<Movement>(PLAYER).0;
    assert!(m.geo_path.is_some());
    assert_eq!(world.comp::<MoveToPawnState>(PLAYER).offset, 0);
    drain(&mut rx);

    // Past `_moveToPawnTimeout + 10`: the port's think would re-aim now.
    world.tick += 25;
    combat::player_combat_tick(&mut world);
    assert_eq!(
        drain_count(&mut rx, opcodes::ACTION_FAIL),
        0,
        "no think moment"
    );
    assert!(world.objects.has_component::<Movement>(&PLAYER));

    combat::arrived_revalidate(&mut world, PLAYER);
    combat::player_combat_tick(&mut world);
    assert_eq!(
        drain_count(&mut rx, opcodes::ACTION_FAIL),
        1,
        "the revalidate's re-aim onto the route's own cell is refused"
    );
}

/// A pick-up chase walking its own geodata route: a player who comes within
/// reach mid-route (here, put there) walks on. Java's think only looks at
/// the 2 s revalidate and the route's end.
#[test]
fn a_routed_pick_up_chase_does_not_stop_in_reach_mid_route() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 8, 16_008, 0);
    let (item, sent, _paths) = pick_up_behind_the_fence(&mut world);
    answer_path(&mut world, sent.to, route_to(sent.to));
    assert!(world.objects.has_component::<Movement>(&PLAYER));

    // Mid-route, inside the 36 pick-up reach of the item.
    world.position_mut(PLAYER).x = 390;
    world.position_mut(PLAYER).y = 16_020;
    combat::player_combat_tick(&mut world);

    assert!(
        world.objects.has_component::<GroundItem>(&item),
        "not picked up between think moments"
    );
    assert!(world.objects.has_component::<Movement>(&PLAYER), "walks on");
}

/// `moveTo` keeps the AI's target: a mob walking in the ATTACK intention
/// announces `MoveToPawn` toward it at offset 0, and still holds it.
#[test]
fn a_move_to_in_attack_announces_move_to_pawn_at_offset_zero() {
    let (mut world, ..) = test_world();
    let mut rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_364, "Monster", 20, 100, 0, 0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = PLAYER;
        ai.pawn_offset = 40;
    }
    drain(&mut rx);

    ai::move_npc_to(&mut world, MOB, 400, 0, 0);

    let pawn = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == opcodes::MOVE_TO_PAWN)
        .expect("MoveToPawn");
    assert_eq!(i32_at(&pawn, 1), MOB);
    assert_eq!(i32_at(&pawn, 5), PLAYER);
    assert_eq!(i32_at(&pawn, 9), 0);
    let ai = *world.comp::<NpcAi>(MOB);
    assert_eq!((ai.target, ai.pawn_offset), (PLAYER, 0));
}

/// `ARRIVED_REVALIDATE` is armed for every leg over 3 s, 2 s in: a player
/// click and an NPC walk alike; a short leg arms none.
#[test]
fn every_long_leg_arms_the_revalidate() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_365, "Monster", 20, 0, 500, 0);
    world.tick = 50;
    let armed = |world: &World, oid: i32| {
        world
            .scheduler
            .pending_for_test()
            .contains(&(70, ScheduledTask::ArrivedRevalidate { object_id: oid }))
    };

    // 100 units at walk speed 60 is under 3 s.
    ai::move_npc_to(&mut world, MOB, 100, 500, 0);
    assert!(!armed(&world, MOB));
    world.objects.remove_component::<Movement>(&MOB);
    // 320 units at 60 is over 3 s.
    ai::move_npc_to(&mut world, MOB, 320, 500, 0);
    assert!(armed(&world, MOB));

    // 500 units at 100 is 5 s.
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(armed(&world, PLAYER));
}

fn routed_mob(world: &mut World) {
    let gtx = world.geo.get_geo_x(400);
    let gty = world.geo.get_geo_y(0);
    world.objects.add_components(
        &MOB,
        Movement(MoveData {
            start_x: 100,
            start_y: 0,
            dest_x: 200,
            dest_y: 0,
            start_tick: world.tick,
            total_ticks: 10,
            speed: 100.0,
            geo_path: Some(GeoPath {
                points: vec![(200, 0, 0), (400, 0, 0)],
                index: 0,
                accurate_tx: 400,
                accurate_ty: 0,
                gtx,
                gty,
            }),
            last_broadcast_tick: Some(world.tick),
            ..Default::default()
        }),
    );
}

/// `isOnGeodataPath`: a re-path onto the cell the route already heads for is
/// refused and the route walks on; another cell leaves the route for the new
/// move.
#[test]
fn an_npc_on_a_route_ignores_a_re_path_to_the_same_cell() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_364, "Monster", 20, 100, 0, 0);
    routed_mob(&mut world);

    ai::move_npc_to(&mut world, MOB, 405, 3, 0);
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("still moving");
    };
    assert_eq!(m.dest_x, 200, "the route's segment walks on");
    assert!(m.geo_path.is_some());

    ai::move_npc_to(&mut world, MOB, 900, 0, 0);
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("moving");
    };
    assert_eq!(m.dest_x, 900, "a new move, off the route");
    assert!(m.geo_path.is_none());
}

/// `moveToLocation`'s first gate, "If no distance to go through, the movement
/// is canceled": `distance < 1` → `notifyAction(ARRIVED)` with no leg, off the
/// geodata too. MOVE_TO becomes ACTIVE; so does ATTACK, whose arrival think
/// finds nobody to hate.
#[test]
fn an_npc_move_under_one_unit_arrives_at_once() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_364, "Monster", 20, 100, 0, 0);

    let ai = world.comp_mut::<NpcAi>(MOB);
    ai.intention = NpcIntention::Attack;
    ai.target = PLAYER;
    ai::move_npc_to(&mut world, MOB, 100, 0, 0);
    assert_eq!(intention(&world, MOB), NpcIntention::Active, "from ATTACK");
    assert!(!world.objects.has_component::<Movement>(&MOB));

    ai::set_move_to_intention(&mut world, MOB, 100, 0, 0);
    assert_eq!(intention(&world, MOB), NpcIntention::Active, "from MOVE_TO");
    assert!(!world.objects.has_component::<Movement>(&MOB));
}
