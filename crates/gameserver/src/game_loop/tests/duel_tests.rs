//! Duels: the challenge handshake, Java's countdown (3 s, the count-4 step
//! and its 20 s wait, 3-2-1), the per-second check, and the endings.

use super::*;

use crate::game_loop::combat::duel;
use crate::model::Player;
use crate::model::components::social::{
    DuelRef, DuelState, PendingRequest, RequestKind, StartingDuel,
};

const A: i32 = 2001;
const B: i32 = 2002;
const A_CID: u32 = 1;
const B_CID: u32 = 2;

/// Two healthy players standing next to each other.
fn duelists(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_caster(world, A_CID, A, 0, 0);
    let b = ingame_caster(world, B_CID, B, 100, 0);
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    (a, b)
}

fn name_of(world: &World, oid: i32) -> String {
    world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .name
        .clone()
}

fn challenge(world: &mut World, from_cid: u32, target: i32) {
    let mut w = PacketWriter::new();
    w.write_string(&name_of(world, target));
    w.write_i32(0); // 1v1
    duel::handle_request_duel_start(world, from_cid, &w.into_bytes());
}

fn answer_with(world: &mut World, cid: u32, party: i32, response: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(party);
    w.write_i32(0); // unused
    w.write_i32(response);
    duel::handle_request_duel_answer(world, cid, &w.into_bytes());
}

fn answer(world: &mut World, cid: u32, accept: bool) {
    answer_with(world, cid, 0, i32::from(accept));
}

/// From the answer: 3 s to the count-4 step, its 20 s, then 3-2-1-begin.
const TO_START: u64 = 30 + 200 + 30;

/// A 1v1 duel between A and B, started.
fn started(world: &mut World) -> u32 {
    challenge(world, A_CID, B);
    answer(world, B_CID, true);
    advance_ticks(world, TO_START);
    *world.duels.keys().next().expect("duel running")
}

fn state(world: &World, oid: i32) -> Option<DuelState> {
    duel::duel_state(world, oid)
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

// ---------------------------------------------------------------------------
// The handshake
// ---------------------------------------------------------------------------

/// A challenge reaches the target as `ExDuelAskStart` and links a duel
/// request between the two.
#[test]
fn challenge_asks_the_target() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut _oa, mut ob) = duelists(&mut world);
    drain(&mut ob);

    challenge(&mut world, A_CID, B);

    assert!(
        world
            .objects
            .get_component::<PendingRequest>(&B)
            .is_some_and(|r| r.kind == RequestKind::Duel && r.answerer && r.other == A),
        "the challenge is pending on the target"
    );
    let pkts = drain(&mut ob);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_ASK_START))
    );
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::C1_HAS_CHALLENGED_YOU_TO_A_DUEL
    ));
}

/// Declining tells the challenger and starts nothing; -1 is "set to refuse".
#[test]
fn declining_ends_it() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    drain(&mut oa);
    answer(&mut world, B_CID, false);
    assert!(!world.objects.has_component::<PendingRequest>(&B));
    assert!(!world.objects.has_component::<PendingRequest>(&A));
    assert!(world.duels.is_empty(), "no duel started");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL
    ));

    challenge(&mut world, A_CID, B);
    drain(&mut oa);
    answer_with(&mut world, B_CID, 0, -1);
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST
    ));
}

/// Accepting creates the duel with both sides only *starting* it: not yet in
/// a duel, but no longer free to duel.
#[test]
fn accepting_creates_a_starting_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);

    assert_eq!(world.duels.len(), 1, "a duel exists");
    for oid in [A, B] {
        assert!(world.objects.has_component::<StartingDuel>(&oid));
        assert!(!duel::is_in_duel(&world, oid), "not in it before the start");
        assert_eq!(
            duel::can_duel(&world, oid),
            Err(server_packets::sm_ids::C1_IS_ALREADY_IN_A_DUEL)
        );
    }
}

/// `addDuel` refuses a PvP-flagged duellist with Java's message.
#[test]
fn a_flagged_duellist_cancels_the_duel_at_once() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    world
        .objects
        .get_component_mut::<crate::model::components::combat::PvpState>(&A)
        .unwrap()
        .flag = 1;
    drain(&mut oa);
    answer(&mut world, B_CID, true);
    assert!(world.duels.is_empty());
    assert!(!world.objects.has_component::<StartingDuel>(&A));
    assert!(!drain(&mut oa).is_empty(), "told why");
}

// ---------------------------------------------------------------------------
// canDuel gates
// ---------------------------------------------------------------------------

/// Below half HP, a player can't duel; the challenger gets the bare reason.
#[test]
fn low_hp_refuses_the_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    {
        let v = world.objects.get_component_mut::<Vitals>(&B).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.4;
    }
    drain(&mut oa);
    challenge(&mut world, A_CID, B);
    assert!(!world.objects.has_component::<PendingRequest>(&B));
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50
    ));
}

/// Someone already in a duel's countdown can't challenge again.
#[test]
fn already_dueling_refuses() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    drain(&mut oa);
    challenge(&mut world, A_CID, B);
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME
    ));
}

/// Too far apart to hear the challenge.
#[test]
fn out_of_range_refuses() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    world.objects.get_component_mut::<Position>(&B).unwrap().x = 9000;
    drain(&mut oa);
    challenge(&mut world, A_CID, B);
    assert!(!world.objects.has_component::<PendingRequest>(&B));
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE
    ));
}

// ---------------------------------------------------------------------------
// Running and ending
// ---------------------------------------------------------------------------

/// Java's countdown: silent for 3 s and through the count-4 step's 20 s
/// wait, then 3-2-1 and the start, with each side in its team colour.
#[test]
fn countdown_runs_down_and_starts() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    drain(&mut oa);

    advance_ticks(&mut world, 30 + 199);
    let pkts = drain(&mut oa);
    assert!(!has_sm(
        &pkts,
        server_packets::sm_ids::THE_DUEL_STARTS_IN_S1_SEC
    ));
    assert_eq!(
        world.duels.values().next().unwrap().conditions.len(),
        2,
        "the conditions were saved at count 4"
    );
    advance_ticks(&mut world, 31);
    let pkts = drain(&mut oa);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::THE_DUEL_STARTS_IN_S1_SEC
    ));
    assert!(has_sm(&pkts, server_packets::sm_ids::LET_THE_DUEL_BEGIN));
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_START))
    );
    assert_eq!(state(&world, A), Some(DuelState::Duelling));
    assert!(!world.objects.has_component::<StartingDuel>(&A));
    let team = |oid| world.objects.get_component::<Player>(&oid).unwrap().team;
    assert_eq!((team(A), team(B)), (1, 2));
    assert!(
        crate::game_loop::combat::pvp::is_player_auto_attackable(&world, A, B),
        "the opponent is fair game"
    );
}

/// A surrender marks the sides, the next check kneels the loser, and the
/// duel ends 5 s after that.
#[test]
fn surrender_ends_the_duel_after_the_kneel() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    started(&mut world);
    drain(&mut oa);

    duel::handle_request_duel_surrender(&mut world, B_CID);
    assert_eq!(state(&world, B), Some(DuelState::Dead));
    assert_eq!(state(&world, A), Some(DuelState::Winner));
    advance_ticks(&mut world, 10);
    assert!(
        drain(&mut oa)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SOCIAL_ACTION),
        "the loser kneels"
    );
    assert_eq!(world.duels.len(), 1, "still running for 5 s");
    advance_ticks(&mut world, 50);
    assert!(world.duels.is_empty(), "the duel is over");
    assert!(!duel::is_in_duel(&world, A) && !duel::is_in_duel(&world, B));
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_HAS_WON_THE_DUEL
    ));
}

/// **A duel never kills.** The losing blow leaves 1 HP, marks the loser
/// `DEAD` with their skills off and takes no more damage; the end restores
/// the saved vitals and the skills.
#[test]
fn losing_blow_does_not_kill() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    started(&mut world);

    let huge = world.objects.get_component::<Vitals>(&B).unwrap().max_hp as f64 * 10.0;
    combat::apply_physical_damage(&mut world, A, B, huge, combat::DamageHit::default());
    assert!(!world.objects.get_component::<Vitals>(&B).unwrap().dead);
    assert_eq!(hp(&world, B), 1.0);
    assert_eq!(state(&world, B), Some(DuelState::Dead));
    assert_eq!(state(&world, A), Some(DuelState::Winner));
    assert!(crate::game_loop::abnormal::all_skills_disabled(&world, B));

    // A `DEAD` duellist takes nothing more.
    combat::apply_physical_damage(&mut world, A, B, 5.0, combat::DamageHit::default());
    assert_eq!(hp(&world, B), 1.0);

    advance_ticks(&mut world, 10 + 50);
    assert!(world.duels.is_empty(), "the duel ended");
    let v = world.objects.get_component::<Vitals>(&B).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "the loser is restored");
    assert!(!crate::game_loop::abnormal::all_skills_disabled(&world, B));
}

/// Drifting too far apart cancels at once, with no winner and nothing
/// restored.
#[test]
fn drifting_apart_cancels() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    started(&mut world);
    drain(&mut oa);
    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_hp = 10.0;
    world.objects.get_component_mut::<Position>(&B).unwrap().x = 50_000;
    advance_ticks(&mut world, 10);
    assert!(world.duels.is_empty(), "the duel was cancelled");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE
    ));
    assert_eq!(hp(&world, A), 10.0, "a cancel restores nothing");
    assert!(world.objects.get_component::<DuelRef>(&A).is_none());
    assert!(duel::can_duel(&world, B).is_ok(), "free to duel again");
}

/// A blow from outside the duel interrupts it, which cancels it.
#[test]
fn an_outsider_hit_interrupts_the_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    let _oc = ingame_caster(&mut world, 3, 2003, 50, 50);
    started(&mut world);
    combat::apply_physical_damage(&mut world, 2003, A, 1.0, combat::DamageHit::default());
    assert_eq!(state(&world, A), Some(DuelState::Interrupted));
    advance_ticks(&mut world, 10);
    assert!(world.duels.is_empty());
}

/// `_duelEndTime` is fixed at creation: the 120 s include the countdown.
#[test]
fn the_clock_runs_from_the_answer() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    let answered = world.tick;
    advance_ticks(&mut world, TO_START);
    assert_eq!(
        world.duels.values().next().unwrap().ends_at_tick,
        answered + 1200
    );
    drain(&mut oa);
    // A timeout is decided like a win: the end follows 5 s later.
    advance_ticks(&mut world, 1200 - TO_START);
    assert_eq!(world.duels.len(), 1);
    advance_ticks(&mut world, 60);
    assert!(world.duels.is_empty());
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE
    ));
}

/// `restorePlayerConditions`: the vitals saved at the count-4 step come
/// back, not a full heal.
#[test]
fn duel_end_restores_the_saved_conditions() {
    let (mut world, ..) = test_world();
    let (_a_rx, _b_rx) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    let (hp60, mp40) = {
        let v = world.objects.get_component_mut::<Vitals>(&A).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.6;
        v.cur_mp = v.max_mp as f64 * 0.4;
        (v.cur_hp, v.cur_mp)
    };
    let duel_id = started(&mut world);
    let _ = duel_id;
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = 1.0;
        v.cur_mp = 1.0;
    }
    duel::handle_request_duel_surrender(&mut world, A_CID);
    advance_ticks(&mut world, 60);
    let v = world.objects.get_component::<Vitals>(&A).unwrap();
    assert_eq!(v.cur_hp, hp60, "A is back at the 60 % HP saved at count 4");
    assert_eq!(v.cur_mp, mp40);
    let vb = world.objects.get_component::<Vitals>(&B).unwrap();
    assert_eq!(vb.cur_hp, vb.max_hp as f64);
}

// ---------------------------------------------------------------------------
// Party duels
// ---------------------------------------------------------------------------

/// Two parties: 2001 leads 2002, 2003 leads 2004 (or alone when `solo_b`).
fn two_parties(world: &mut World, solo_b: bool) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    use crate::model::components::social::PartyRef;
    add_stadium_zone(world);
    let rxs = vec![
        ingame_caster(world, 1, 2001, 0, 0),
        ingame_caster(world, 2, 2002, 50, 0),
        ingame_caster(world, 3, 2003, 100, 0),
        ingame_caster(world, 4, 2004, 150, 0),
    ];
    for oid in [2001, 2002, 2003, 2004] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let pairs: &[(i32, Option<i32>)] = if solo_b {
        &[(2001, Some(2002)), (2003, None)]
    } else {
        &[(2001, Some(2002)), (2003, Some(2004))]
    };
    for &(leader, member) in pairs {
        let pid = world.next_party_id;
        world.next_party_id += 1;
        let seq = world.next_request_seq();
        world.parties.insert(
            pid,
            model::party::Party::new(leader, LootRule::FindersKeepers, seq),
        );
        world.objects.add_components(&leader, PartyRef(pid));
        if let Some(m) = member {
            crate::game_loop::party::add_party_member(world, pid, m);
        }
    }
    rxs
}

fn party_challenge(world: &mut World, target: i32) {
    let mut w = PacketWriter::new();
    w.write_string(&name_of(world, target));
    w.write_i32(1);
    duel::handle_request_duel_start(world, 1, &w.into_bytes());
}

/// The party-duel arc: the ask lands on the target party's leader, both
/// parties are ported into an arena instance at count 4, a knockout with a
/// teammate still standing hands the win to the other party (Java's rule),
/// and the end restores everyone and ports them back.
#[test]
fn a_party_duel_fights_in_an_instance_and_returns_everyone() {
    use crate::model::components::space::{InstanceId, Position};
    let (mut world, ..) = test_world();
    let mut rxs = two_parties(&mut world, false);
    drain(&mut rxs[2]);

    party_challenge(&mut world, 2004);
    assert!(
        world
            .objects
            .get_component::<PendingRequest>(&2003)
            .is_some_and(|r| r.answerer),
        "the target party's leader got the ask"
    );
    assert!(!drain(&mut rxs[2]).is_empty(), "ExDuelAskStart to leader B");
    answer_with(&mut world, 3, 1, 1);
    for oid in [2001, 2002, 2003, 2004] {
        assert!(
            world.objects.has_component::<StartingDuel>(&oid),
            "{oid} starting"
        );
    }

    // Template 147, team A's pick 0, team B's inclusive pick 3 + 0.
    world.force_rolls([0, 0, 0]);
    advance_ticks(&mut world, 30);
    let inst = world.duels.values().next().unwrap().instance_id;
    assert!(inst != 0, "arena instance created");
    for (oid, x) in [
        (2001, -89597),
        (2002, -89597),
        (2003, -86544),
        (2004, -86544),
    ] {
        assert_eq!(
            world.objects.get_component::<InstanceId>(&oid).map(|i| i.0),
            Some(inst),
            "{oid} in the arena"
        );
        assert_eq!(world.objects.get_component::<Position>(&oid).unwrap().x, x);
    }

    advance_ticks(&mut world, 200 + 30);
    for oid in [2001, 2002, 2003, 2004] {
        assert_eq!(state(&world, oid), Some(DuelState::Duelling), "{oid} live");
    }

    // 2004 falls while 2003 still stands: party A wins.
    for oid in [2001, 2002, 2003, 2004] {
        // The test client never sends `Appearing`, which clears the flag.
        if let Some(p) = world
            .objects
            .get_component_mut::<crate::model::Player>(&oid)
        {
            p.teleporting = false;
        }
    }
    let huge = world.objects.get_component::<Vitals>(&2004).unwrap().max_hp as f64 * 10.0;
    combat::apply_physical_damage(&mut world, 2001, 2004, huge, combat::DamageHit::default());
    assert_eq!(hp(&world, 2004), 1.0);
    assert_eq!(state(&world, 2001), Some(DuelState::Winner));
    assert_eq!(state(&world, 2002), Some(DuelState::Winner));

    advance_ticks(&mut world, 10);
    assert!(
        !world.instances.contains(inst),
        "the arena goes on the decision"
    );
    advance_ticks(&mut world, 50);
    assert!(world.duels.is_empty(), "duel resolved");
    for (oid, x) in [(2001, 0), (2002, 50), (2003, 100), (2004, 150)] {
        assert!(!world.objects.has_component::<DuelRef>(&oid));
        assert!(!world.objects.has_component::<InstanceId>(&oid));
        assert_eq!(world.objects.get_component::<Position>(&oid).unwrap().x, x);
        let v = world.objects.get_component::<Vitals>(&oid).unwrap();
        assert_eq!(v.cur_hp, v.max_hp as f64, "{oid} vitals restored");
    }
}

/// Any member may surrender a party duel: the whole party is `DEAD`.
#[test]
fn a_member_surrender_forfeits_the_whole_party_duel() {
    let (mut world, ..) = test_world();
    let _rxs = two_parties(&mut world, true);
    party_challenge(&mut world, 2003);
    answer_with(&mut world, 3, 1, 1);
    world.force_rolls([0, 0, 0]);
    advance_ticks(&mut world, TO_START);
    assert_eq!(state(&world, 2002), Some(DuelState::Duelling));

    duel::handle_request_duel_surrender(&mut world, 2);
    assert_eq!(state(&world, 2001), Some(DuelState::Dead));
    assert_eq!(state(&world, 2002), Some(DuelState::Dead));
    assert_eq!(state(&world, 2003), Some(DuelState::Winner));
    advance_ticks(&mut world, 60);
    assert!(world.duels.is_empty(), "the surrender ended the duel");
}

/// `onRemoveFromParty`: a member leaving their party mid-duel goes back to
/// their spot and out of the duel.
#[test]
fn leaving_the_party_leaves_the_duel() {
    use crate::model::components::space::Position;
    let (mut world, ..) = test_world();
    let _rxs = two_parties(&mut world, false);
    party_challenge(&mut world, 2003);
    answer_with(&mut world, 3, 1, 1);
    world.force_rolls([0, 0, 0]);
    advance_ticks(&mut world, TO_START);
    let pid = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&2002)
        .unwrap()
        .0;
    crate::game_loop::party::remove_party_member(
        &mut world,
        pid,
        2002,
        crate::game_loop::party::LeaveType::Left,
    );
    assert!(!duel::is_in_duel(&world, 2002));
    assert_eq!(
        world.objects.get_component::<Position>(&2002).unwrap().x,
        50
    );
    assert_eq!(world.duels.len(), 1, "the rest fight on");
}
