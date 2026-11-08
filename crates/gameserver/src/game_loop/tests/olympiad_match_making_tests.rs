//! The Olympiad window: `OlympiadMatchMaking` (0x17A),
//! `OlympiadMatchMakingCancel` (0x17B) and `OlympiadUI` (0x1A3).

use super::*;
use crate::db::OlympiadEomRow;
use crate::model::Player;
use crate::model::components::player::{Prisoner, PrisonerInfo};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{OlympiadRecord, sm_ids};

const P: i32 = 100;
/// A 4th class (Duelist).
const DUELIST: i32 = 88;
const INFO: i16 = 0x1FD;
const RECORD: i16 = 0x1FE;
const RESULT: i16 = 0x224;
/// 2026-11-08 12:00 UTC.
const NOW: i64 = 1_794_139_200_000;

fn window() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.forced_now_millis = Some(NOW);
    world
        .data
        .categories
        .insert_for_test("FOURTH_CLASS_GROUP", &[DUELIST]);
    let mut rx = ingame_player(&mut world, 1, P, 0, 0, 0);
    set_level_class(&mut world, P, 76, DUELIST);
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .base_class_id = DUELIST;
    world.olympiad.in_comp_period = true;
    world.olympiad.comp_end_ms = NOW + 3_600_000;
    world.olympiad.current_cycle = 3;
    drain(&mut rx);
    (world, rx)
}

fn send(world: &mut World, op: u16, body: &[u8]) {
    on_packet(world, 1, ex_packet(op, body));
}

fn payload(out: &[Vec<u8>], op: i16) -> Option<Vec<u8>> {
    out.iter().find(|p| is_ex(p, op)).map(|p| p[3..].to_vec())
}

#[test]
fn match_making_registers_and_answers() {
    let (mut world, mut rx) = window();
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    assert!(world.olympiad.non_class_registers.contains(&P));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_HAVE_REGISTERED_IN_THE_WORLD_OLYMPIAD
    ));
    assert_eq!(payload(&out, RESULT).unwrap(), [1, 1, 0, 0, 0]);
    let info = payload(&out, INFO).unwrap();
    assert_eq!(info[0], 2);
    assert_eq!(i32::from_le_bytes(info[1..5].try_into().unwrap()), 3600);
    let record = payload(&out, RECORD).unwrap();
    // Points 10, then registered and rule 1 at the end.
    assert_eq!(i32::from_le_bytes(record[0..4].try_into().unwrap()), 10);
    assert_eq!(record[record.len() - 5], 1);
    assert_eq!(record[record.len() - 4..], [1, 0, 0, 0]);
}

/// A character short of the 4th class at 75 is told so and still answered.
#[test]
fn match_making_wants_the_fourth_class_at_75() {
    let (mut world, mut rx) = window();
    world.objects.get_component_mut::<Player>(&P).unwrap().level = 74;
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    assert!(!world.olympiad.is_registered(P));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::CHARACTER_S_LEVEL_IS_TOO_LOW));
    assert!(payload(&out, RESULT).is_some() && payload(&out, RECORD).is_some());
}

/// The first gates refuse without an answer.
#[test]
fn the_first_gates_answer_nothing() {
    let (mut world, mut rx) = window();
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .reputation = -1;
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    assert!(payload(&drain(&mut rx), RESULT).is_none());
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .reputation = 0;

    world.olympiad.comp_end_ms = NOW + 599_999;
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS
    ));
    assert!(payload(&out, RESULT).is_none());
    world.olympiad.comp_end_ms = NOW + 3_600_000;

    world.objects.add_components(
        &P,
        PrisonerInfo(Prisoner {
            sentence_time: 60_000,
            ..Default::default()
        }),
    );
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_USE_THIS_FUNCTION_IN_THE_UNDERGROUND_LABYRINTH
    ));
    assert!(payload(&out, RESULT).is_none());
    assert!(!world.olympiad.is_registered(P));
}

/// Registration closes 20 minutes before the end, though match making only
/// stops at 10.
#[test]
fn registration_closes_twenty_minutes_before_the_end() {
    let (mut world, mut rx) = window();
    world.olympiad.comp_end_ms = NOW + 900_000;
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    assert!(!world.olympiad.is_registered(P));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::GAME_PARTICIPATION_REQUEST_MUST_BE_FILED_NOT_EARLIER_THAN_10_MIN_AFTER_THE_GAME_ENDS
    ));
    assert!(payload(&out, RESULT).is_some());
}

#[test]
fn cancel_leaves_the_list() {
    let (mut world, mut rx) = window();
    // The unregister gate asks for the 3rd/4th class at 55.
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING, &[]);
    drain(&mut rx);
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING_CANCEL, &[1]);
    assert!(!world.olympiad.is_registered(P));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_HAVE_BEEN_REMOVED_FROM_THE_OLYMPIAD_WAITING_LIST
    ));
    assert_eq!(payload(&out, RESULT).unwrap(), [0, 1, 0, 0, 0]);
    assert_eq!(payload(&out, INFO).unwrap()[0], 1);

    // Another rule only answers, with that rule.
    send(&mut world, exop::EX_OLYMPIAD_MATCH_MAKING_CANCEL, &[2]);
    let out = drain(&mut rx);
    assert_eq!(payload(&out, RESULT).unwrap(), [0, 2, 0, 0, 0]);
    let record = payload(&out, RECORD).unwrap();
    assert_eq!(record[record.len() - 4..], [2, 0, 0, 0]);
}

/// The previous season is the base class's top row, ranked among all rows.
#[test]
fn the_record_reads_the_class_top_row() {
    let (mut world, _rx) = window();
    let row = |class_id, points, comp_won, comp_lost| OlympiadEomRow {
        class_id,
        name: String::new(),
        points,
        comp_done: comp_won + comp_lost,
        comp_won,
        comp_lost,
    };
    world.olympiad.eom_nobles = vec![
        row(DUELIST, 50, 3, 2),
        row(DUELIST, 70, 5, 1),
        row(90, 90, 9, 0),
    ];
    assert!(world.olympiad.nobles.is_empty());
    let record = crate::game_loop::olympiad::match_making::olympiad_record(&mut world, P, 1);
    assert_eq!(
        record,
        Some(OlympiadRecord {
            points: 10,
            won: 0,
            lost: 0,
            remaining_weekly_matches: world.cfg.olympiad.max_weekly_matches,
            previous_class: DUELIST,
            previous_place_total: 2,
            previous_place: 1,
            previous_points: 70,
            previous_wins: 5,
            previous_loses: 1,
            season_year: 2026,
            season_month: 11,
            in_comp_period: true,
            current_cycle: 3,
            registered: false,
            game_rule_type: 1,
        })
    );
    // `getNoblePoints` made a record.
    assert_eq!(world.olympiad.nobles[&P].points, 10);
}

#[test]
fn the_ui_sends_the_record() {
    let (mut world, mut rx) = window();
    send(&mut world, exop::EX_OLYMPIAD_UI, &[]);
    assert!(payload(&drain(&mut rx), RECORD).is_some());
}
