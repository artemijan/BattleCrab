use super::*;
use crate::game_loop::combat::target::npc_chat::interact_with_npc;
use crate::game_loop::space::position;
use commons::number::ToNumber;
use data::model::components::combat::QueuedAction;
use data::model::components::space::{Following, MoveToPawnState, PathWait, RegionCell};
use data::model::movement::{GeoPath, MoveData};
use geo::worker::PathEvent;
use network::server_packets::opcodes;

const ME: i32 = 31_101;
const MOB: i32 = 31_301;
const MOB_ID: i32 = 93_001;
const FOLK: i32 = NPC_OID + 3_301;
const FOLK_ID: i32 = 93_301;
const OTHER: i32 = NPC_OID + 3_402;

fn stop_moves(pkts: &[Vec<u8>]) -> usize {
    pkts.iter().filter(|p| p[0] == opcodes::STOP_MOVE).count()
}

fn last_leg(world: &World) -> Movement {
    Movement(MoveData {
        start_x: 300,
        dest_x: 290,
        start_tick: world.tick,
        total_ticks: 1,
        speed: 100.0,
        ..Default::default()
    })
}

fn player_on_a_chase_leg(world: &mut World) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_caster(world, 1, ME, 300, 0);
    let leg = last_leg(world);
    world.objects.add_components(&ME, leg);
    world.objects.add_components(
        &ME,
        MoveToPawnState {
            target_object_id: MOB,
            offset: 40,
            timeout_tick: 0,
        },
    );
    rx
}

fn run_until_arrived(world: &mut World, oid: i32) {
    for _ in 0..20 {
        world.tick += 1;
        visibility::movement_tick(world);
        if !world.objects.has_component::<Movement>(&oid) {
            return;
        }
    }
    panic!("{oid} never arrived");
}

fn pawn_offset_of_player(world: &World) -> i32 {
    world.comp::<MoveToPawnState>(ME).offset
}

fn mob_on_a_chase_leg(world: &mut World) {
    add_test_npc(world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    let leg = last_leg(world);
    world.objects.add_components(&MOB, leg);
    let ai = world.comp_mut::<NpcAi>(MOB);
    ai.intention = NpcIntention::MoveTo;
    ai.target = ME;
    ai.pawn_offset = 40;
    ai.thinking = true;
}

#[test]
fn a_chase_leg_ending_on_the_movement_tick_sends_stop_move() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    mob_on_a_chase_leg(&mut world);
    drain(&mut rx);

    run_until_arrived(&mut world, MOB);

    let ai = world.comp::<NpcAi>(MOB);
    assert_eq!(ai.pawn_offset, 0);
    assert_eq!(ai.intention, NpcIntention::Active);
    let pkts = drain(&mut rx);
    let arrival = pkts
        .iter()
        .position(|p| is_for(p, opcodes::MOVE_TO_LOCATION, MOB))
        .expect("arrival MoveToLocation");
    let stop = pkts
        .iter()
        .position(|p| is_for(p, opcodes::STOP_MOVE, MOB))
        .expect("StopMove");
    assert!(arrival < stop);
}

#[test]
fn a_casting_npc_ignores_its_movement_tick_arrival() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    mob_on_a_chase_leg(&mut world);
    world
        .objects
        .add_components(&MOB, Casting(cast_of(4001, ME)));
    drain(&mut rx);

    run_until_arrived(&mut world, MOB);

    let ai = world.comp::<NpcAi>(MOB);
    assert_eq!(ai.pawn_offset, 40);
    assert_eq!(ai.intention, NpcIntention::MoveTo);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_for(p, opcodes::STOP_MOVE, MOB))
    );
}

#[test]
fn a_players_arrival_says_stop_move_only_at_the_end_of_a_chase() {
    for (label, offset, casting, left, stops) in [
        ("a chase leg", 40, false, 0, true),
        ("a plain walk", 0, false, 0, false),
        ("a chase leg while casting", 40, true, 40, false),
    ] {
        let (mut world, _db, _l) = combat_test_world();
        let mut rx = player_on_a_chase_leg(&mut world);
        world.comp_mut::<MoveToPawnState>(ME).offset = offset;
        if casting {
            world
                .objects
                .add_components(&ME, Casting(cast_of(4001, MOB)));
        }
        drain(&mut rx);

        run_until_arrived(&mut world, ME);

        assert_eq!(pawn_offset_of_player(&world), left, "{label}: the offset");
        let pkts = drain(&mut rx);
        let place = |opcode: u8| pkts.iter().position(|p| is_for(p, opcode, ME));
        let stop = place(opcodes::STOP_MOVE);
        assert_eq!(stop.is_some(), stops, "{label}: StopMove");
        if stops {
            let arrival = place(opcodes::MOVE_TO_LOCATION);
            assert!(
                arrival.is_some() && arrival < stop,
                "{label}: the arrival MoveToLocation goes first"
            );
        }
    }
}

#[test]
fn stopping_a_chase_zeroes_its_offset() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = player_on_a_chase_leg(&mut world);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    let leg = last_leg(&world);
    world.objects.add_components(&MOB, leg);
    world.comp_mut::<NpcAi>(MOB).pawn_offset = 40;
    drain(&mut rx);

    position::stop_movement(&mut world, MOB);
    position::stop_movement(&mut world, ME);

    assert_eq!(world.comp::<NpcAi>(MOB).pawn_offset, 0);
    assert_eq!(pawn_offset_of_player(&world), 0);
    let pkts = drain(&mut rx);
    assert!(pkts.iter().any(|p| is_for(p, opcodes::STOP_MOVE, MOB)));
    assert!(pkts.iter().any(|p| is_for(p, opcodes::STOP_MOVE, ME)));
}

#[test]
fn a_walk_closes_by_a_fraction_of_what_is_left_and_arrives_early() {
    use data::model::components::space::Collision;
    use data::model::components::stats::Speeds;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    let speed = world
        .objects
        .get_component::<Speeds>(&ME)
        .map(Speeds::move_speed)
        .expect("speeds");
    let radius = 9.0;
    world.comp_mut::<Collision>(ME).radius = radius;
    position::requests::handle_move_to_location(
        &mut world,
        1,
        &move_body((1300, 1000, 0), (1000, 1000, 0), 1),
    );
    let mut acc = 1000.0_f64;
    let mut ticks = 0;
    loop {
        ticks += 1;
        advance_world(&mut world, 1);
        let dx = 1300.0 - acc;
        let delta = (dx.abs() - radius).max(0.00001);
        let fraction = if delta > 1.0 {
            speed / 10.0 / delta
        } else {
            f64::MAX
        };
        let x = world.position(ME).x;
        if fraction > 1.0 {
            assert_eq!(x, 1300, "placed on the destination");
            assert!(!world.objects.has_component::<Movement>(&ME), "arrived");
            break;
        }
        acc += dx * fraction;
        assert_eq!(x, acc.to_i32(), "tick {ticks}");
        assert!(world.objects.has_component::<Movement>(&ME));
    }
    let linear = (3000.0 / speed).ceil().to_u64();
    assert!(
        ticks < linear,
        "{ticks} ticks, the plain walk takes {linear}"
    );
}

#[test]
fn the_offset_destination_is_truncated() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    add_test_npc(&mut world, MOB, 25_901, "Monster", 10, 900, 993, 0);
    let mover = combat::combatant(&world, ME).unwrap();
    let target = combat::combatant(&world, MOB).unwrap();
    let (x, y, _, _) = combat::pawn_destination(&mover, &target, 50.0).unwrap();
    // distance √10049 ≈ 100.24, walked 55.24: (−55.11, −3.86), truncated rather
    // than rounded.
    assert_eq!((x, y), (945, 997), "rounding would give y 996");
}

fn move_data(world: &World, oid: i32) -> Option<MoveData> {
    world
        .objects
        .get_component::<Movement>(&oid)
        .map(|Movement(m)| m.clone())
}

#[test]
fn a_sub_unit_move_drops_a_plain_leg_under_way() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    ai::set_move_to_intention(&mut world, MOB, 1300, 0, 0);
    assert!(move_data(&world, MOB).is_some(), "the leg is under way");

    ai::set_move_to_intention(&mut world, MOB, 300, 0, 0);

    assert!(move_data(&world, MOB).is_none());
    assert_eq!(intention(&world, MOB), NpcIntention::Active);
}

#[test]
fn a_sub_unit_move_on_a_route_goes_on_to_the_next_point() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    world.objects.add_components(
        &MOB,
        Movement(MoveData {
            start_x: 300,
            dest_x: 400,
            start_tick: world.tick,
            total_ticks: 10,
            speed: 100.0,
            geo_path: Some(GeoPath {
                points: vec![(400, 0, 0), (500, 100, 0), (600, 100, 0)],
                index: 0,
                accurate_tx: 610,
                accurate_ty: 100,
                gtx: 0,
                gty: 0,
            }),
            ..Default::default()
        }),
    );
    world.comp_mut::<NpcAi>(MOB).intention = NpcIntention::MoveTo;
    drain(&mut rx);

    ai::move_npc_to(&mut world, MOB, 300, 0, 0);

    let m = move_data(&world, MOB).expect("still walking its route");
    assert_eq!(m.geo_path.as_ref().unwrap().index, 1);
    assert_eq!((m.start_x, m.dest_x, m.dest_y), (300, 500, 100));
    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_for(p, opcodes::MOVE_TO_LOCATION, MOB))
    );
}

#[test]
fn a_chase_already_in_reach_arrives_at_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    ai::set_move_to_intention(&mut world, MOB, 1300, 0, 0);
    world.comp_mut::<NpcAi>(MOB).thinking = true;
    drain(&mut rx);

    ai::movement::chase(&mut world, MOB, ME, 400.0);

    assert!(move_data(&world, MOB).is_none());
    assert_eq!(intention(&world, MOB), NpcIntention::Active);
    let ai = world.comp::<NpcAi>(MOB);
    assert_eq!((ai.target, ai.pawn_offset), (ME, 0));
    let pkts = drain(&mut rx);
    let stop = pkts
        .iter()
        .position(|p| is_for(p, opcodes::STOP_MOVE, MOB))
        .expect("StopMove");
    let pawn = pkts
        .iter()
        .position(|p| is_for(p, opcodes::MOVE_TO_PAWN, MOB))
        .expect("MoveToPawn");
    assert!(stop < pawn);
}

#[test]
fn a_stop_during_a_path_search_drops_the_search() {
    let (mut world, ..) = test_world();
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, geo::synthetic_region(geo::fence_column));
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;
    let mut rx = ingame_player(&mut world, 1, ME, 8, 16_008, 0);
    let item = drop_on_ground(&mut world, 57, 3, (400, 16_008, 0));
    combat::start_pickup_intent(&mut world, ME, item);
    let to = paths.try_recv().expect("the fence: a search").to;
    let seq = world.comp::<PathWait>(ME).seq;
    drain(&mut rx);

    position::stop_movement(&mut world, ME);

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(
        world
            .objects
            .get_component::<MoveToPawnState>(&ME)
            .map_or(0, |s| s.offset),
        0
    );
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == opcodes::STOP_MOVE),
        "the stop is announced"
    );

    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: ME,
            to,
            path: Some(vec![(8, 16_200, 0), (390, 16_200, 0), (to.0, to.1, 0)]),
        },
    );
    assert!(
        !world.objects.has_component::<Movement>(&ME),
        "the stale reply starts nothing"
    );
}

#[test]
fn an_npc_stop_during_a_path_search_drops_it() {
    let (mut world, _db, _l) = combat_test_world();
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    world.objects.add_components(&MOB, PathWait { seq: 1 });
    world.comp_mut::<NpcAi>(MOB).pawn_offset = 40;

    position::stop_movement(&mut world, MOB);

    assert!(!world.objects.has_component::<PathWait>(&MOB));
    assert_eq!(world.comp::<NpcAi>(MOB).pawn_offset, 0);
}

#[test]
fn talking_to_an_npc_mid_search_stops_the_player() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    let seq = world.next_path_seq();
    world.objects.add_components(&FOLK, PathWait { seq });
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}

fn hold_back_a_move(world: &mut World) {
    let queued = QueuedAction::Move { x: 9, y: 9, z: 0 };
    world.objects.add_components(&ME, queued);
}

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
        Intent(data::model::PlayerIntent::Follow {
            target_object_id: OTHER,
        }),
    );
    hold_back_a_move(&mut world);
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 1);
}

#[test]
fn talking_while_standing_keeps_the_queue() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    hold_back_a_move(&mut world);
    drain(&mut rx);

    interact_with_npc(&mut world, 1, ME, FOLK);

    assert!(world.objects.has_component::<QueuedAction>(&ME));
    assert_eq!(stop_moves(&drain(&mut rx)), 0);
}

#[test]
fn a_swing_refused_for_the_region_stops_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 50, 50, 0, 0);
    world.objects.add_components(&ME, RegionCell((0, 0, 0)));
    world.objects.add_components(&FOLK, RegionCell((5, 5, 0)));
    world.objects.add_components(
        &ME,
        Intent(data::model::PlayerIntent::Attack {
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
