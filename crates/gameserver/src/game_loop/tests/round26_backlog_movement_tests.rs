//! Round 26 backlog, movement slice
//! (`parity-audit-2026-12-24-round26-backlog-movement.md`).

use super::*;
use crate::geo::worker::PathEvent;
use crate::model::components::space::{MoveToPawnState, PathWait};
use crate::network::server_packets::opcodes;
use crate::scheduler::ScheduledTask;

const PLAYER: i32 = 8961;
const MOB: i32 = 9361;

/// Region 20_18 (world x, y in [0, 32768)) with a 32-unit fence at world x
/// 160..176: seen over, not walked through.
fn install_fence_region(world: &mut World) {
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(
            20,
            18,
            crate::geo::synthetic_region(crate::geo::fence_column),
        );
}

fn observe_paths(world: &mut World) -> std::sync::mpsc::Receiver<PathRequest> {
    let (tx, rx) = std::sync::mpsc::channel();
    world.path = tx;
    rx
}

fn player_at(world: &mut World, x: i32, y: i32) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, PLAYER, x, y, 0);
    let s = world.objects.get_component_mut::<Speeds>(&PLAYER).unwrap();
    s.run_spd = 100.0;
    s.running = true;
    rx
}

fn read_i32(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn dest(world: &World, oid: i32) -> (i32, i32, i32) {
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&oid) else {
        panic!("no move");
    };
    (m.dest_x, m.dest_y, m.dest_z)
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
    install_fence_region(&mut world);
    let paths = observe_paths(&mut world);
    let mut rx = player_at(&mut world, 8, 16008);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        400,
        16008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );

    combat::start_pickup_intent(&mut world, PLAYER, item);
    let sent = requests(&paths);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].playable && !sent[0].attackable);
    assert!(sent[0].to.0 > 300);
    combat::player_combat_tick(&mut world);
    assert!(requests(&paths).is_empty(), "one search in flight");

    let seq = world
        .objects
        .get_component::<PathWait>(&PLAYER)
        .unwrap()
        .seq;
    drain(&mut rx);
    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: PLAYER,
            to: sent[0].to,
            path: None,
        },
    );

    let (x, _, _) = dest(&world, PLAYER);
    assert!(x > 8 && x < 160, "verified short of the fence at {x}");
    let pawn = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == opcodes::MOVE_TO_PAWN)
        .expect("MoveToPawn");
    assert_eq!(read_i32(&pawn, 5), item);
    assert_eq!(read_i32(&pawn, 9), 36);
}

/// A chase that gets a route walks it on `MoveToLocation` and zeroes
/// `_clientMovingToPawnOffset`.
#[test]
fn a_routed_chase_zeroes_the_pawn_offset() {
    let (mut world, ..) = test_world();
    install_fence_region(&mut world);
    let paths = observe_paths(&mut world);
    let _rx = player_at(&mut world, 8, 16008);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        400,
        16008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    combat::start_pickup_intent(&mut world, PLAYER, item);
    let to = requests(&paths)[0].to;
    let seq = world
        .objects
        .get_component::<PathWait>(&PLAYER)
        .unwrap()
        .seq;

    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: PLAYER,
            to,
            path: Some(vec![(8, 16200, 0), (300, 16200, 0), (to.0, to.1, 0)]),
        },
    );

    let Some(Movement(m)) = world.objects.get_component::<Movement>(&PLAYER) else {
        panic!("no move");
    };
    assert!(m.geo_path.is_some());
    assert_eq!(
        world
            .objects
            .get_component::<MoveToPawnState>(&PLAYER)
            .unwrap()
            .offset,
        0
    );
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
    assert_eq!(read_i32(&pawn, 1), MOB);
    assert_eq!(read_i32(&pawn, 5), PLAYER);
    assert_eq!(read_i32(&pawn, 9), 0);
    let ai = *world.objects.get_component::<NpcAi>(&MOB).unwrap();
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
