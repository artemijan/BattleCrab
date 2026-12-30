//! Duels (G20), 1v1: the challenge handshake, the countdown, and the
//! consequence-free ending.

use super::*;

use crate::game_loop::combat::duel::{self, DuelResult};
use data::model::Player;
use data::model::components::social::DuelRef;

const A: i32 = 2001;
const B: i32 = 2002;
const A_CID: u32 = 1;
const B_CID: u32 = 2;
/// From the accept to `startDuel`: the first countdown run 3 s later
/// (count 4, silent), the 20 s wait, then counts 3, 2, 1 and the start.
const TO_START: u64 = 260;
/// From the start to the end of a decided duel: the next 1 s condition
/// check, then `ScheduleEndDuelTask` 5 s later.
const TO_DECIDED_END: u64 = 61;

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

/// Whether a request is waiting on `oid` (Java `_activeRequester`).
fn has_requester(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::Player>(&oid)
        .is_some_and(|p| p.active_request.is_some())
}

fn answer(world: &mut World, cid: u32, accept: bool) {
    let mut w = PacketWriter::new();
    w.write_i32(0); // partyDuel
    w.write_i32(0); // unused
    w.write_i32(if accept { 1 } else { 0 });
    duel::handle_request_duel_answer(world, cid, &w.into_bytes());
}

// ---------------------------------------------------------------------------
// The handshake
// ---------------------------------------------------------------------------

/// A challenge reaches the target as `ExDuelAskStart` and parks a pending
/// answer on them.
#[test]
fn challenge_asks_the_target() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut _oa, mut ob) = duelists(&mut world);
    drain(&mut ob);

    challenge(&mut world, A_CID, B);

    assert!(
        has_requester(&world, B),
        "the challenge is pending on the target"
    );
    let pkts = drain(&mut ob);
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_ASK_START)),
        "the target is asked"
    );
}

/// Declining tells the challenger and starts nothing.
#[test]
fn declining_ends_it() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    drain(&mut oa);

    answer(&mut world, B_CID, false);

    assert!(
        !has_requester(&world, B),
        "the pending challenge is cleared"
    );
    assert!(world.duels.is_empty(), "no duel started");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL
    ));
}

/// Accepting starts the countdown and marks both sides as dueling, so neither
/// can be challenged again.
#[test]
fn accepting_starts_the_countdown() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);

    answer(&mut world, B_CID, true);

    assert_eq!(world.duels.len(), 1, "a duel exists");
    assert!(duel::is_in_duel(&world, A) && duel::is_in_duel(&world, B));
    assert!(duel::are_dueling(&world, A, B));
}

/// A player with a challenge waiting on them is on another task: a second
/// challenge does not reach them.
#[test]
fn a_challenged_player_is_on_another_task() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    drain(&mut oa);

    challenge(&mut world, A_CID, B);

    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER
    ));
}

/// A client set to refuse duels answers -1, and the challenger is told so.
#[test]
fn an_automatic_refusal_names_the_setting() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    drain(&mut oa);

    let mut w = PacketWriter::new();
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(-1);
    duel::handle_request_duel_answer(&mut world, B_CID, &w.into_bytes());

    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST
    ));
    assert!(!has_requester(&world, B));
    assert!(world.duels.is_empty());
}

// ---------------------------------------------------------------------------
// canDuel gates
// ---------------------------------------------------------------------------

/// Below half HP, a player can't duel — and the challenger is told which
/// reason applies.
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

    assert!(!has_requester(&world, B), "no challenge is sent");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50
    ));
}

/// Someone already dueling can't be challenged again.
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

    assert!(!has_requester(&world, B));
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE
    ));
}

// ---------------------------------------------------------------------------
// Running and ending
// ---------------------------------------------------------------------------

/// The countdown announces each second and then begins the duel.
#[test]
fn countdown_runs_down_and_starts() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    drain(&mut oa);

    // Five countdown steps take it to zero and start the duel.
    advance_ticks(&mut world, TO_START);

    let pkts = drain(&mut oa);
    // Java's countdown is silent at 4: three "begins in" lines, not four.
    let begins = pkts
        .iter()
        .filter(|p| {
            has_sm(
                std::slice::from_ref(p),
                server_packets::sm_ids::THE_DUEL_WILL_BEGIN_IN_S1_SEC,
            )
        })
        .count();
    assert_eq!(begins, 3, "3, 2, 1");
    assert!(
        has_sm(&pkts, server_packets::sm_ids::LET_THE_DUEL_BEGIN),
        "the duel began"
    );
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DUEL_START)),
        "ExDuelStart went out"
    );
    let d = world.duels.values().next().expect("still running");
    assert!(d.ends_at_tick > world.tick, "the 120 s clock is set");
}

/// Surrendering hands the win to the opponent and clears the duel.
#[test]
fn surrender_ends_the_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);
    drain(&mut oa);

    duel::handle_request_duel_surrender(&mut world, B_CID);
    assert!(
        !world.duels.is_empty(),
        "decided at the next check, not at once"
    );

    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "the duel is over");
    assert!(!duel::is_in_duel(&world, A) && !duel::is_in_duel(&world, B));
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::C1_HAS_WON_THE_DUEL
    ));
}

/// **A duel never kills.** The losing blow stops at 1 HP and declares the
/// other side winner (`onPlayerDefeat`); the next condition check ends the
/// duel — the loser is alive and restored afterwards.
#[test]
fn losing_blow_does_not_kill() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);

    // A blow far exceeding B's remaining CP and HP.
    let huge = world.objects.get_component::<Vitals>(&B).unwrap().max_hp as f64 * 100.0;
    combat::apply_physical_damage(&mut world, A, B, huge, combat::DamageHit::default());

    let v = world.objects.get_component::<Vitals>(&B).unwrap();
    assert!(!v.dead, "the duel loser is not killed");
    assert_eq!(v.cur_hp, 1.0, "stopped at 1 HP");
    let id = *world
        .duels
        .keys()
        .next()
        .expect("still running until the check");
    assert_eq!(world.duels[&id].winner_team, 1, "A declared winner");

    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "the duel ended");
    // Restored on the way out.
    let v = world.objects.get_component::<Vitals>(&B).unwrap();
    assert_eq!(v.cur_hp, v.max_hp as f64, "the loser is restored");
}

/// `PlayerStatus.reduceHp`: CP soaks a duel blow first. A hit that CP
/// covers is no defeat, even when it is bigger than the HP left — the old
/// guard compared it with HP before CP and ended the duel.
#[test]
fn a_blow_cp_soaks_is_no_defeat() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);
    world
        .objects
        .get_component_mut::<Vitals>(&B)
        .unwrap()
        .cur_hp = 10.0;
    {
        let pv = world.objects.get_component_mut::<PlayerVitals>(&B).unwrap();
        (pv.max_cp, pv.cur_cp) = (1000, 1000.0);
    }

    combat::player_receive_damage(&mut world, B, A, 500.0);
    assert_eq!(
        world.objects.get_component::<Vitals>(&B).unwrap().cur_hp,
        10.0
    );
    let d = world.duels.values().next().expect("the duel goes on");
    assert_eq!(d.winner_team, 0);
    assert!(d.defeated.is_empty());
}

/// Any lethal damage to a duellist ends in defeat, not death — a monster's
/// too (`newHp <= 0` with `isInDuel()`, whoever the attacker).
#[test]
fn a_monsters_lethal_blow_is_a_duel_defeat() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 150, 0, 0);
    let huge = world.objects.get_component::<Vitals>(&B).unwrap().max_hp as f64 * 100.0;

    combat::player_receive_damage(&mut world, B, NPC_OID, huge);
    let v = world.objects.get_component::<Vitals>(&B).unwrap();
    assert!(!v.dead);
    assert_eq!(v.cur_hp, 1.0);
    assert_eq!(world.duels.values().next().unwrap().winner_team, 1);
}

/// `DUELSTATE_DEAD`: once knocked out, a duellist takes no more damage from
/// a player.
#[test]
fn a_defeated_duellist_takes_no_more_player_damage() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);
    let huge = world.objects.get_component::<Vitals>(&B).unwrap().max_hp as f64 * 100.0;
    combat::player_receive_damage(&mut world, B, A, huge);
    assert_eq!(
        world.objects.get_component::<Vitals>(&B).unwrap().cur_hp,
        1.0
    );

    combat::player_receive_damage(&mut world, B, A, huge);
    let v = world.objects.get_component::<Vitals>(&B).unwrap();
    assert!(!v.dead);
    assert_eq!(v.cur_hp, 1.0, "the second blow was dropped");
}

/// `DUELSTATE_INTERRUPTED`: a player from outside the duel hitting a
/// duellist, or a duellist hitting a monster, cancels a 1v1 on the next
/// check.
#[test]
fn an_outside_hit_interrupts_the_duel() {
    for outsider_hits in [true, false] {
        let (mut world, _db, _l) = cast_test_world();
        let (_oa, _ob) = duelists(&mut world);
        let _oc = ingame_caster(&mut world, 3, 2003, 50, 0);
        challenge(&mut world, A_CID, B);
        answer(&mut world, B_CID, true);
        advance_ticks(&mut world, TO_START);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 150, 0, 0);
        let id = *world.duels.keys().next().unwrap();

        if outsider_hits {
            combat::player_receive_damage(&mut world, B, 2003, 1.0);
        } else {
            combat::npc_receive_damage(&mut world, NPC_OID, A, 1.0, combat::DamageHit::default());
        }
        assert!(
            world.duels[&id].interrupted,
            "outsider_hits={outsider_hits}"
        );
        advance_ticks(&mut world, 11);
        assert!(
            world.duels.is_empty(),
            "cancelled, outsider_hits={outsider_hits}"
        );
    }
}

/// Drifting too far apart cancels the duel with no winner.
#[test]
fn drifting_apart_cancels() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    advance_ticks(&mut world, TO_START);
    drain(&mut oa);

    world.objects.get_component_mut::<Position>(&B).unwrap().x = 50_000;
    advance_ticks(&mut world, 20);

    assert!(world.duels.is_empty(), "the duel was cancelled");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE
    ));
}

/// Ending clears the duel marker from both sides so they can duel again.
#[test]
fn ending_clears_the_duel_state() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    let duel_id = *world.duels.keys().next().unwrap();

    duel::end_duel(&mut world, duel_id, DuelResult::Canceled);

    assert!(world.objects.get_component::<DuelRef>(&A).is_none());
    assert!(world.objects.get_component::<DuelRef>(&B).is_none());
    assert!(duel::can_duel(&world, A).is_ok(), "free to duel again");
}

/// `restorePlayerConditions`: the duel restores the **pre-duel snapshot**, not
/// a full heal — a challenger who stood at 60 % HP when the conditions were
/// saved walks away at 60 %, however the fight went.
#[test]
fn duel_end_restores_the_preduel_snapshot() {
    let (mut world, ..) = test_world();
    let (_a_rx, _b_rx) = duelists(&mut world);
    // A stands at 60 % HP / 40 % MP before accepting.
    let (hp60, mp40) = {
        let v = world.objects.get_component_mut::<Vitals>(&A).unwrap();
        v.cur_hp = v.max_hp as f64 * 0.6;
        v.cur_mp = v.max_mp as f64 * 0.4;
        (v.cur_hp, v.cur_mp)
    };
    challenge(&mut world, A_CID, B);
    answer(&mut world, B_CID, true);
    let duel_id = *world.duels.keys().next().expect("duel created");
    advance_ticks(&mut world, TO_START);

    // The fight wears both down.
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = 1.0;
        v.cur_mp = 1.0;
    }
    duel::end_duel(&mut world, duel_id, DuelResult::Timeout);

    let v = world.objects.get_component::<Vitals>(&A).unwrap();
    assert_eq!(v.cur_hp, hp60, "A is back at the 60 % HP they accepted at");
    assert_eq!(v.cur_mp, mp40, "…and the 40 % MP");
    let vb = world.objects.get_component::<Vitals>(&B).unwrap();
    assert_eq!(
        vb.cur_hp, vb.max_hp as f64,
        "B accepted at full and comes back full"
    );
}

// ---------------------------------------------------------------------------
// Party duels (G27)
// ---------------------------------------------------------------------------

/// The full party-duel arc: leaders handshake (the ask lands on the target's
/// party LEADER even when a member was challenged), everyone is teleported
/// into a private arena instance at count 4, the team whose last member is
/// knocked out loses (Java's inverted `teamdefeated` test, fixed), and the
/// end restores vitals, teleports everyone back and tears the instance down.
#[test]
fn a_party_duel_fights_in_an_instance_and_returns_everyone() {
    use data::model::components::social::PartyRef;
    use data::model::components::space::{InstanceId, Position};
    let (mut world, ..) = test_world();
    let _ra = ingame_caster(&mut world, 1, 2001, 0, 0);
    let _ra2 = ingame_caster(&mut world, 2, 2002, 50, 0);
    let mut rb = ingame_caster(&mut world, 3, 2003, 100, 0);
    let _rb2 = ingame_caster(&mut world, 4, 2004, 150, 0);
    for oid in [2001, 2002, 2003, 2004] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    // Two parties: A leads 2001+2002, B leads 2003+2004.
    for (leader, member) in [(2001, 2002), (2003, 2004)] {
        let pid = world.next_party_id;
        world.next_party_id += 1;
        let seq = world.next_request_seq();
        world.parties.insert(
            pid,
            model::party::Party::new(leader, LootRule::FindersKeepers, seq),
        );
        world.objects.add_components(&leader, PartyRef(pid));
        crate::game_loop::party::add_party_member(&mut world, pid, member);
    }
    drain(&mut rb);

    // Leader A challenges MEMBER 2004 — the ask must land on leader B (2003).
    let mut w = PacketWriter::new();
    w.write_string(&name_of(&world, 2004));
    w.write_i32(1); // party duel
    duel::handle_request_duel_start(&mut world, 1, &w.into_bytes());
    assert!(
        has_requester(&world, 2003),
        "the target party's leader got the ask"
    );
    assert!(!drain(&mut rb).is_empty(), "ExDuelAskStart to leader B");

    // Leader B accepts; the countdown starts with everyone locked in.
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(&mut world, 3, &w.into_bytes());
    for oid in [2001, 2002, 2003, 2004] {
        assert!(world.objects.has_component::<DuelRef>(&oid), "{oid} locked");
    }

    // Count 5 → 4: the teleport step (roll picks the arena template).
    world.force_rolls([0, 0, 0]); // arena, team A spot, team B spot
    advance_ticks(&mut world, 31);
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
            "{oid} scoped into the arena"
        );
        assert_eq!(
            world.objects.get_component::<Position>(&oid).unwrap().x,
            x,
            "{oid} at its team's end"
        );
    }

    // 20 s grace + the remaining 3 countdown seconds → the fight is live.
    advance_ticks(&mut world, 200 + 31);
    let duel_id = *world.duels.keys().next().unwrap();
    assert!(world.duels[&duel_id].ends_at_tick > 0, "battle started");

    // A knocks out 2004 while 2003 still stands: no winner yet.
    let capped = duel::duel_lethal_guard(&mut world, 2004, 1e9);
    assert!(capped, "the blow is capped, never lethal");
    assert_eq!(
        world.objects.get_component::<Vitals>(&2004).unwrap().cur_hp,
        1.0
    );
    assert_eq!(world.duels[&duel_id].winner_team, 0, "2003 still stands");
    // The last of team B falls: team A wins.
    assert!(duel::duel_lethal_guard(&mut world, 2003, 1e9));
    assert_eq!(world.duels[&duel_id].winner_team, 1);

    // The next condition tick decides it and the end comes 5 s later:
    // everyone restored, back home, freed.
    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "duel resolved");
    assert!(!world.instances.contains(inst), "arena instance torn down");
    for (oid, x) in [(2001, 0), (2002, 50), (2003, 100), (2004, 150)] {
        assert!(!world.objects.has_component::<DuelRef>(&oid));
        assert!(!world.objects.has_component::<InstanceId>(&oid));
        assert_eq!(
            world.objects.get_component::<Position>(&oid).unwrap().x,
            x,
            "{oid} teleported back where they stood"
        );
        let v = world.objects.get_component::<Vitals>(&oid).unwrap();
        assert_eq!(v.cur_hp, v.max_hp as f64, "{oid} vitals restored");
    }
}

/// Any member may surrender a party duel — the whole team forfeits.
#[test]
fn a_member_surrender_forfeits_the_whole_party_duel() {
    use data::model::components::social::PartyRef;
    let (mut world, ..) = test_world();
    let mut ra = ingame_caster(&mut world, 1, 2001, 0, 0);
    let _ra2 = ingame_caster(&mut world, 2, 2002, 50, 0);
    let _rb = ingame_caster(&mut world, 3, 2003, 100, 0);
    for oid in [2001, 2002, 2003] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let pid = world.next_party_id;
    world.next_party_id += 1;
    let seq = world.next_request_seq();
    world.parties.insert(
        pid,
        model::party::Party::new(2001, LootRule::FindersKeepers, seq),
    );
    world.objects.add_components(&2001, PartyRef(pid));
    crate::game_loop::party::add_party_member(&mut world, pid, 2002);
    let pid2 = world.next_party_id;
    world.next_party_id += 1;
    let seq2 = world.next_request_seq();
    world.parties.insert(
        pid2,
        model::party::Party::new(2003, LootRule::FindersKeepers, seq2),
    );
    world.objects.add_components(&2003, PartyRef(pid2));

    let mut w = PacketWriter::new();
    w.write_string(&name_of(&world, 2003));
    w.write_i32(1);
    duel::handle_request_duel_start(&mut world, 1, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(&mut world, 3, &w.into_bytes());
    world.force_roll(0);
    advance_ticks(&mut world, 31 + 200 + 31);
    let duel_id = *world.duels.keys().next().unwrap();
    assert!(world.duels[&duel_id].ends_at_tick > 0);

    // The NON-leader 2002 gives up — team A (2001+2002) loses as one.
    duel::handle_request_duel_surrender(&mut world, 2);
    assert_eq!(world.duels[&duel_id].winner_team, 2);
    drain(&mut ra);
    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "the surrender ended the duel");
    let won = server_packets::system_message_with(
        server_packets::sm_ids::C1_S_PARTY_HAS_WON_THE_DUEL,
        &[server_packets::SmParam::PlayerName(name_of(&world, 2003))],
    );
    assert!(drain(&mut ra).contains(&won), "team B's leader is named");
}
