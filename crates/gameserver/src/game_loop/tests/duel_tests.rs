use super::*;
use commons::number::ToNumber;
use data::model::Player;

use crate::game_loop::combat::duel::{self, DuelResult};
use data::model::components::social::DuelRef;

const A: i32 = 2001;
const B: i32 = 2002;
const A_CID: u32 = 1;
const B_CID: u32 = 2;
/// First count 3 s after the accept, a 20 s wait, then counts 3, 2, 1 and the
/// start.
const TO_START: u64 = 260;
/// The next 1 s condition check, then the end 5 s later.
const TO_DECIDED_END: u64 = 61;

fn duelists(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_caster(world, A_CID, A, 0, 0);
    let b = ingame_caster(world, B_CID, B, 100, 0);
    for oid in [A, B] {
        let v = world.vitals_mut(oid);
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    (a, b)
}

fn challenge(world: &mut World, from_cid: u32, target: i32, party_duel: bool) {
    let mut w = PacketWriter::new();
    w.write_string(&world.player(target).name);
    w.write_i32(i32::from(party_duel));
    duel::handle_request_duel_start(world, from_cid, &w.into_bytes());
}

fn has_requester(world: &World, oid: i32) -> bool {
    world.comp_is::<Player>(oid, |p| p.active_request.is_some())
}

const ACCEPT: i32 = 1;
const DECLINE: i32 = 0;
const REFUSE_ALWAYS: i32 = -1;

fn answer(world: &mut World, cid: u32, party_duel: bool, response: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(i32::from(party_duel));
    w.write_i32(0); // unused
    w.write_i32(response);
    duel::handle_request_duel_answer(world, cid, &w.into_bytes());
}

fn fighting(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let clients = duelists(world);
    challenge(world, A_CID, B, false);
    answer(world, B_CID, false, ACCEPT);
    advance_ticks(world, TO_START);
    clients
}

/// Leaders are 2001 and 2003; `2000 + n` is client `n`.
fn two_parties(world: &mut World) -> [UnboundedReceiver<bytes::Bytes>; 4] {
    let clients = [1, 2, 3, 4].map(|n| {
        let oid = 2000 + n.to_i32();
        let rx = ingame_caster(world, n, oid, (n.to_i32() - 1) * 50, 0);
        let v = world.vitals_mut(oid);
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
        rx
    });
    make_party(world, &[2001, 2002], LootRule::FindersKeepers);
    make_party(world, &[2003, 2004], LootRule::FindersKeepers);
    clients
}

#[test]
fn challenge_asks_the_target() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut _oa, mut ob) = duelists(&mut world);
    drain(&mut ob);

    challenge(&mut world, A_CID, B, false);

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

#[test]
fn declining_ends_it() {
    use server_packets::sm_ids;
    for (response, line) in [
        (DECLINE, sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL),
        (
            REFUSE_ALWAYS,
            sm_ids::C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST,
        ),
    ] {
        let (mut world, _db, _l) = cast_test_world();
        let (mut oa, _ob) = duelists(&mut world);
        challenge(&mut world, A_CID, B, false);
        assert!(has_requester(&world, B), "answer {response}: asked");
        drain(&mut oa);

        answer(&mut world, B_CID, false, response);

        assert!(
            !has_requester(&world, B),
            "answer {response}: the pending challenge is cleared"
        );
        assert!(world.duels.is_empty(), "answer {response}: no duel started");
        assert!(has_sm(&drain(&mut oa), line), "answer {response}");
    }
}

#[test]
fn accepting_starts_the_countdown() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B, false);

    answer(&mut world, B_CID, false, ACCEPT);

    assert_eq!(world.duels.len(), 1, "a duel exists");
    assert!(duel::is_in_duel(&world, A) && duel::is_in_duel(&world, B));
    assert!(duel::are_dueling(&world, A, B));
}

#[test]
fn a_refused_challenge_names_the_reason() {
    use server_packets::sm_ids;
    type Setup = fn(&mut World);
    let cases: [(&str, Setup, i16); 4] = [
        (
            "the target is below half HP",
            |world| {
                let v = world.vitals_mut(B);
                v.cur_hp = f64::from(v.max_hp) * 0.4;
            },
            sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50,
        ),
        (
            "too far apart to hear it",
            |world| world.position_mut(B).x = 9000,
            sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
        ),
        (
            "a challenge already waits on the target",
            |world| challenge(world, A_CID, B, false),
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
        ),
        (
            "already dueling",
            |world| {
                challenge(world, A_CID, B, false);
                answer(world, B_CID, false, ACCEPT);
            },
            sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME,
        ),
    ];
    for (why, setup, line) in cases {
        let (mut world, _db, _l) = cast_test_world();
        let (mut oa, mut ob) = duelists(&mut world);
        setup(&mut world);
        let waiting = has_requester(&world, B);
        drain(&mut oa);
        drain(&mut ob);

        challenge(&mut world, A_CID, B, false);

        assert_eq!(has_requester(&world, B), waiting, "{why}: nothing new");
        assert!(
            !got(&drain(&mut ob), server_packets::opcodes::EX_DUEL_ASK_START),
            "{why}: the target is not asked"
        );
        assert!(has_sm(&drain(&mut oa), line), "{why}");
    }
}

#[test]
fn countdown_runs_down_and_starts() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B, false);
    answer(&mut world, B_CID, false, ACCEPT);
    drain(&mut oa);

    advance_ticks(&mut world, TO_START);

    let pkts = drain(&mut oa);
    // The countdown is silent at 4: three "begins in" lines, not four.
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

#[test]
fn surrender_ends_the_duel() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = fighting(&mut world);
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

#[test]
fn a_lethal_blow_is_a_defeat_not_a_death() {
    for (who, attacker) in [("the opponent", A), ("a monster", NPC_OID)] {
        let (mut world, _db, _l) = cast_test_world();
        let (_oa, _ob) = fighting(&mut world);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 150, 0, 0);

        let huge = f64::from(world.vitals(B).max_hp) * 100.0;
        if attacker == A {
            combat::apply_physical_damage(&mut world, A, B, huge, combat::DamageHit::default());
        } else {
            combat::player_receive_damage(&mut world, B, attacker, huge);
        }

        let v = world.vitals(B);
        assert!(!v.dead, "{who}: the duel loser is not killed");
        assert_eq!(v.cur_hp, 1.0, "{who}: stopped at 1 HP");
        let duel = world.duels.values().next();
        let duel = duel.expect("still running until the check");
        assert_eq!(duel.winner_team, 1, "{who}: A declared winner");

        advance_ticks(&mut world, TO_DECIDED_END);
        assert!(world.duels.is_empty(), "{who}: the duel ended");
        let v = world.vitals(B);
        assert_eq!(
            v.cur_hp,
            f64::from(v.max_hp),
            "{who}: the loser is restored"
        );
    }
}

#[test]
fn a_blow_cp_soaks_is_no_defeat() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = fighting(&mut world);
    world.vitals_mut(B).cur_hp = 10.0;
    {
        let pv = world.comp_mut::<PlayerVitals>(B);
        (pv.max_cp, pv.cur_cp) = (1000, 1000.0);
    }

    combat::player_receive_damage(&mut world, B, A, 500.0);
    assert_eq!(world.vitals(B).cur_hp, 10.0);
    let d = world.duels.values().next().expect("the duel goes on");
    assert_eq!(d.winner_team, 0);
    commons::assert_empty!(d.defeated);
}

#[test]
fn a_defeated_duellist_takes_no_more_player_damage() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = fighting(&mut world);
    let huge = f64::from(world.vitals(B).max_hp) * 100.0;
    combat::player_receive_damage(&mut world, B, A, huge);
    assert_eq!(world.vitals(B).cur_hp, 1.0);

    combat::player_receive_damage(&mut world, B, A, huge);
    let v = world.vitals(B);
    assert!(!v.dead);
    assert_eq!(v.cur_hp, 1.0, "the second blow was dropped");
}

#[test]
fn an_outside_hit_interrupts_the_duel() {
    for outsider_hits in [true, false] {
        let (mut world, _db, _l) = cast_test_world();
        let (_oa, _ob) = fighting(&mut world);
        let _oc = ingame_caster(&mut world, 3, 2003, 50, 0);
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

#[test]
fn drifting_apart_cancels() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, _ob) = fighting(&mut world);
    drain(&mut oa);

    world.position_mut(B).x = 50_000;
    advance_ticks(&mut world, 20);

    assert!(world.duels.is_empty(), "the duel was cancelled");
    assert!(has_sm(
        &drain(&mut oa),
        server_packets::sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE
    ));
}

#[test]
fn ending_clears_the_duel_state() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duelists(&mut world);
    challenge(&mut world, A_CID, B, false);
    answer(&mut world, B_CID, false, ACCEPT);
    let duel_id = *world.duels.keys().next().unwrap();

    duel::end_duel(&mut world, duel_id, DuelResult::Canceled);

    assert!(world.objects.get_component::<DuelRef>(&A).is_none());
    assert!(world.objects.get_component::<DuelRef>(&B).is_none());
    assert!(duel::can_duel(&world, A).is_ok(), "free to duel again");
}

#[test]
fn duel_end_restores_the_preduel_snapshot() {
    let (mut world, ..) = test_world();
    let (_a_rx, _b_rx) = duelists(&mut world);
    let (hp60, mp40) = {
        let v = world.vitals_mut(A);
        v.cur_hp = f64::from(v.max_hp) * 0.6;
        v.cur_mp = f64::from(v.max_mp) * 0.4;
        (v.cur_hp, v.cur_mp)
    };
    challenge(&mut world, A_CID, B, false);
    answer(&mut world, B_CID, false, ACCEPT);
    let duel_id = *world.duels.keys().next().expect("duel created");
    advance_ticks(&mut world, TO_START);

    for oid in [A, B] {
        let v = world.vitals_mut(oid);
        v.cur_hp = 1.0;
        v.cur_mp = 1.0;
    }
    duel::end_duel(&mut world, duel_id, DuelResult::Timeout);

    let v = world.vitals(A);
    assert_eq!(v.cur_hp, hp60, "A is back at the 60 % HP they accepted at");
    assert_eq!(v.cur_mp, mp40, "…and the 40 % MP");
    let vb = world.vitals(B);
    assert_eq!(
        vb.cur_hp,
        f64::from(vb.max_hp),
        "B accepted at full and comes back full"
    );
}

#[test]
fn a_party_duel_fights_in_an_instance_and_returns_everyone() {
    use data::model::components::space::InstanceId;
    let (mut world, ..) = test_world();
    let [_ra, _ra2, mut rb, _rb2] = two_parties(&mut world);
    drain(&mut rb);

    challenge(&mut world, 1, 2004, true);
    assert!(
        has_requester(&world, 2003),
        "the target party's leader got the ask"
    );
    assert!(
        got(&drain(&mut rb), server_packets::opcodes::EX_DUEL_ASK_START),
        "ExDuelAskStart to leader B"
    );

    answer(&mut world, 3, true, ACCEPT);
    for oid in [2001, 2002, 2003, 2004] {
        assert!(world.objects.has_component::<DuelRef>(&oid), "{oid} locked");
    }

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
        assert_eq!(world.position(oid).x, x, "{oid} at its team's end");
    }

    advance_ticks(&mut world, 200 + 31);
    let duel_id = *world.duels.keys().next().unwrap();
    assert!(world.duels[&duel_id].ends_at_tick > 0, "battle started");

    let capped = duel::duel_lethal_guard(&mut world, 2004, 1e9);
    assert!(capped, "the blow is capped, never lethal");
    assert_eq!(world.vitals(2004).cur_hp, 1.0);
    assert_eq!(world.duels[&duel_id].winner_team, 0, "2003 still stands");
    assert!(duel::duel_lethal_guard(&mut world, 2003, 1e9));
    assert_eq!(world.duels[&duel_id].winner_team, 1);

    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "duel resolved");
    assert!(!world.instances.contains(inst), "arena instance torn down");
    for (oid, x) in [(2001, 0), (2002, 50), (2003, 100), (2004, 150)] {
        assert!(!world.objects.has_component::<DuelRef>(&oid));
        assert!(!world.objects.has_component::<InstanceId>(&oid));
        assert_eq!(
            world.position(oid).x,
            x,
            "{oid} teleported back where they stood"
        );
        let v = world.vitals(oid);
        assert_eq!(v.cur_hp, f64::from(v.max_hp), "{oid} vitals restored");
    }
}

#[test]
fn a_member_surrender_forfeits_the_whole_party_duel() {
    let (mut world, ..) = test_world();
    let [mut ra, _ra2, _rb, _rb2] = two_parties(&mut world);
    challenge(&mut world, 1, 2003, true);
    answer(&mut world, 3, true, ACCEPT);
    world.force_roll(0);
    advance_ticks(&mut world, 31 + 200 + 31);
    let duel_id = *world.duels.keys().next().unwrap();
    assert!(world.duels[&duel_id].ends_at_tick > 0);

    duel::handle_request_duel_surrender(&mut world, 2);
    assert_eq!(world.duels[&duel_id].winner_team, 2);
    drain(&mut ra);
    advance_ticks(&mut world, TO_DECIDED_END);
    assert!(world.duels.is_empty(), "the surrender ended the duel");
    let won = server_packets::system_message_with(
        server_packets::sm_ids::C1_S_PARTY_HAS_WON_THE_DUEL,
        &[server_packets::SmParam::PlayerName(
            world.player(2003).name.clone(),
        )],
    );
    assert!(drain(&mut ra).contains(&won), "team B's leader is named");
}
