//! Round 29 backlog, AI/quest leftovers
//! (`parity-audit-2026-12-24-round29-backlog-leftovers.md`). Deterministic:
//! no roll is left unpinned, no wall clock.

use super::*;
use crate::model::movement::{GeoPath, MoveData};
use crate::network::server_packets::opcodes;

const ME: i32 = 29_101;
const MOB: i32 = 29_301;
const MOB_ID: i32 = 92_901;

fn intention(world: &World, oid: i32) -> NpcIntention {
    world
        .objects
        .get_component::<NpcAi>(&oid)
        .unwrap()
        .intention
}

fn move_data(world: &World, oid: i32) -> Option<MoveData> {
    world
        .objects
        .get_component::<Movement>(&oid)
        .map(|Movement(m)| m.clone())
}

// --- §2: the in-place arrival's moveToNextRoutePoint -----------------------

/// `onActionArrived`'s `moveToNextRoutePoint`: a plain leg still under way
/// is dropped (`_move = null`) by a sub-unit move, which then arrives.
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

/// A move on a geodata route goes on to its next route point instead: the
/// intention stays MOVE_TO and the new segment is announced.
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
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::MoveTo;
    }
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

// --- §1: a chase whose target is already inside the offset -----------------

/// `moveToPawn` → `moveToLocation`'s `distance - offset <= 0` →
/// `notifyAction(ARRIVED)`: the leg under way is dropped,
/// `clientStoppedMoving` zeroes the offset and sends `StopMove`, then
/// `moveToPawn`'s tail announces `MoveToPawn` anyway.
#[test]
fn a_chase_already_in_reach_arrives_at_once() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 5, 300, 0, 0);
    ai::set_move_to_intention(&mut world, MOB, 1300, 0, 0);
    // The chase comes from the NPC's own think, which does not think again.
    world
        .objects
        .get_component_mut::<NpcAi>(&MOB)
        .unwrap()
        .thinking = true;
    drain(&mut rx);

    crate::game_loop::npc::ai::movement::chase(&mut world, MOB, ME, 400.0);

    assert!(move_data(&world, MOB).is_none());
    assert_eq!(intention(&world, MOB), NpcIntention::Active);
    let ai = world.objects.get_component::<NpcAi>(&MOB).unwrap();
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

// --- §3: Q493's kill sends the killer's log list once ----------------------

/// `Quest.addKillId`'s tail sends `getNpcLogList(killer)`; Q493's
/// `actionForEachPlayer` sends nothing itself, so the party mate who also
/// took the kill gets no list, and the killer one.
#[test]
fn q493_kill_sends_the_log_list_to_the_killer_once() {
    use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
    use crate::model::components::social::Quests;
    const MATE: i32 = 29_401;
    const Q493: &str = "Q00493_KickingOutUnwelcomeGuests";
    let is_log = |p: &Vec<u8>| {
        is_ex(p, opcodes::EX_QUEST_NPC_LOG_LIST)
            && i32::from_le_bytes(p[3..7].try_into().unwrap()) == 493
    };

    let (mut world, mut rx) = ti_world(95);
    let georgio = npc_here(&mut world, 33515);
    talk(&mut world, georgio, Q493);
    event(&mut world, georgio, Q493, "33515-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q493), Some(1));
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    let mut mate_rx = ingame_player(&mut world, 2, MATE, p.x + 100, p.y, p.z);
    let mut quests = Quests::default();
    let qs = quests.0.entry(Q493.to_string()).or_default();
    qs.state = model::quest::state::STARTED;
    qs.vars.insert("cond".into(), "1".into());
    world.objects.add_components(&MATE, quests);
    super::affect_tests::put_in_party(&mut world, PLAYER, MATE);
    drain(&mut rx);
    drain(&mut mate_rx);

    kill(&mut world, 23147);

    assert_eq!(drain(&mut rx).iter().filter(|p| is_log(p)).count(), 1);
    assert_eq!(drain(&mut mate_rx).iter().filter(|p| is_log(p)).count(), 0);
    let quests = world.objects.get_component::<Quests>(&MATE).unwrap();
    assert_eq!(
        quests.0[Q493].vars.get("23147").map(String::as_str),
        Some("1"),
        "the mate took the kill"
    );
}
