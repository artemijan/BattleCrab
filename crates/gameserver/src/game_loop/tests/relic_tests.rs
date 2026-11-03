//! The relic window: the login restore's skills, collection bonuses and
//! combat power, the window's packets, the active relic, and the summons.

use super::*;
use crate::db::{RelicCollectionRow, RelicRow};
use crate::game_loop::character::inventory;
use crate::game_loop::character::relics;
use crate::game_loop::helpers::{player_var_int, set_account_var_int, set_player_var_int};
use crate::model::components::player::PlayerRelics;
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::components::stats::CombatPower;
use crate::network::server_packets::{opcodes, sm_ids};
use commons::network::PacketReader;

const PLAYER: i32 = 4101;
/// Common and Enhanced Princess Molrang Doll, family 1, skill 50702.
const MOLRANG: i32 = 1;
const MOLRANG_ENHANCED: i32 = 2;
/// Common Deiman Doll, skill 50703.
const DEIMAN: i32 = 3;
/// Mythic Glakias Doll: skill 50579 at levels 6 to 9, 72 combat power.
const GLAKIAS_MYTHIC: i32 = 96;
/// "Idol Doll I": six relics, option 96595.
const IDOL_DOLL_I: i32 = 1;
const IDOL_DOLL_I_RELICS: [i32; 6] = [1, 3, 5, 7, 27, 9];

fn relic_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, rx, _db) = relic_world_with_db();
    (world, rx)
}

fn relic_world_with_db() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _db_tx, db_rx, _link) = test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx, db_rx)
}

fn relic(relic_id: i32, level: i32) -> RelicRow {
    RelicRow {
        relic_id,
        level,
        count: 0,
        index: 0,
        summon_time: 0,
    }
}

fn set_relics(world: &mut World, relics: Vec<RelicRow>, collections: Vec<RelicCollectionRow>) {
    let r = world
        .objects
        .get_component_mut::<PlayerRelics>(&PLAYER)
        .unwrap();
    r.relics = relics;
    r.collections = collections;
}

fn idol_doll_i(count: usize) -> Vec<RelicCollectionRow> {
    IDOL_DOLL_I_RELICS[..count]
        .iter()
        .enumerate()
        .map(|(index, &relic_id)| RelicCollectionRow {
            collection_id: IDOL_DOLL_I,
            relic_id,
            level: 0,
            index: index as i32,
        })
        .collect()
}

fn option_skill(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<OptionSkills>(&PLAYER)
        .and_then(|o| o.0.get(&skill_id).copied())
}

fn book_skill(world: &World, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .and_then(|b| b.0.get(&skill_id).copied())
}

fn has_option(world: &World, option_id: i32) -> bool {
    crate::game_loop::skills::effects::buffs_snapshot(world, PLAYER, |b| Some(b.skill_id))
        .contains(&(-1_000_000 - option_id))
}

fn ex_bodies(out: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    out.iter()
        .filter(|p| is_ex(p, sub))
        .map(|p| p[3..].to_vec())
        .collect()
}

#[test]
fn the_login_restore_gives_the_family_skills_and_the_collection_bonuses() {
    let (mut world, _rx) = relic_world();
    set_relics(
        &mut world,
        vec![
            relic(MOLRANG, 0),
            relic(MOLRANG_ENHANCED, 0),
            relic(DEIMAN, 0),
            relic(GLAKIAS_MYTHIC, 2),
        ],
        idol_doll_i(6),
    );
    relics::on_enter_world(&mut world, PLAYER);
    // The family's best is the Enhanced one, at its skill level 2.
    assert_eq!(option_skill(&world, 50702), Some(2));
    assert_eq!(option_skill(&world, 50703), Some(1));
    assert_eq!(option_skill(&world, 50579), Some(8), "+2 Glakias");
    assert!(has_option(&world, 96595));
    let cp = world.objects.get_component::<CombatPower>(&PLAYER).unwrap();
    assert_eq!((cp.relic_effect, cp.relic_collection), (1 + 72, 0));
    assert!(cp.send_pending);

    // Five of six registered: no option.
    let (mut world, _rx) = relic_world();
    set_relics(&mut world, vec![relic(MOLRANG, 0)], idol_doll_i(5));
    relics::on_enter_world(&mut world, PLAYER);
    assert!(!has_option(&world, 96595));
}

#[test]
fn the_login_lists() {
    let (world, _rx) = relic_world();
    let held = PlayerRelics {
        relics: vec![
            relic(MOLRANG, 0),
            RelicRow {
                index: 300,
                ..relic(DEIMAN, 0)
            },
        ],
        collections: idol_doll_i(6),
    };
    let list = crate::network::server_packets::ex_relics_list(&held.relics);
    let mut r = PacketReader::new(&list[3..]);
    let ints: Vec<i32> = std::iter::from_fn(|| r.read_i32()).collect();
    assert_eq!(
        ints,
        [1, 140, 1, MOLRANG, 0, 0],
        "the index-300 one is unconfirmed"
    );

    let info = relics::collection_info_packet(&world, &held);
    let mut r = PacketReader::new(&info[3..]);
    assert_eq!(
        [r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()],
        [Some(1), Some(82), Some(1), Some(IDOL_DOLL_I)]
    );
    assert_eq!(r.read_u8(), Some(1), "complete");
    assert_eq!(r.read_i32(), Some(6));
    assert_eq!((r.read_i32(), r.read_i32()), (Some(1), Some(0)));
}

#[test]
fn opening_the_window_reports_the_active_relic_and_the_points() {
    let (mut world, mut rx) = relic_world();
    set_relics(&mut world, vec![relic(MOLRANG_ENHANCED, 0)], vec![]);
    set_player_var_int(&mut world, PLAYER, relics::ACTIVE_RELIC, MOLRANG_ENHANCED);
    set_player_var_int(&mut world, PLAYER, &relics::exchange_key(2), 30);
    drain(&mut rx);
    relics::handle_open_ui(&mut world, 1);
    let out = drain(&mut rx);
    let subs: Vec<i16> = out
        .iter()
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .collect();
    let mut expected = vec![
        opcodes::EX_RELICS_ACTIVE_INFO,
        opcodes::EX_RELICS_LIST,
        opcodes::EX_RELICS_EXCHANGE_LIST,
        opcodes::EX_RELICS_POINT_INFO,
    ];
    expected.extend([opcodes::EX_RELICS_EXCHANGE; 9]);
    assert_eq!(subs, expected);
    assert_eq!(
        ex_bodies(&out, opcodes::EX_RELICS_ACTIVE_INFO)[0],
        [MOLRANG_ENHANCED.to_le_bytes(), 0i32.to_le_bytes()].concat()
    );
    // Slot 2: grade, points, 165 / 11, 11.
    let points = &ex_bodies(&out, opcodes::EX_RELICS_POINT_INFO)[0];
    let mut r = PacketReader::new(&points[4 + 2 * 16..]);
    assert_eq!(
        [r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()],
        [Some(2), Some(30), Some(15), Some(11)]
    );
    let exchange = &ex_bodies(&out, opcodes::EX_RELICS_EXCHANGE)[2];
    assert_eq!(
        &exchange[..9],
        [&2i32.to_le_bytes()[..], &[1], &30i32.to_le_bytes()].concat()
    );

    // An active relic no longer held reads as none, and is cleared.
    set_player_var_int(&mut world, PLAYER, relics::ACTIVE_RELIC, DEIMAN);
    relics::handle_open_ui(&mut world, 1);
    let out = drain(&mut rx);
    assert_eq!(ex_bodies(&out, opcodes::EX_RELICS_ACTIVE_INFO)[0], [0u8; 8]);
    assert_eq!(player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, -1), 0);
}

#[test]
fn the_active_relic_stores_its_first_skill_a_level_up() {
    let (mut world, mut rx) = relic_world();
    set_relics(
        &mut world,
        vec![relic(MOLRANG, 0), relic(MOLRANG_ENHANCED, 0)],
        vec![],
    );
    relics::on_enter_world(&mut world, PLAYER);
    assert_eq!(option_skill(&world, 50702), Some(2));
    drain(&mut rx);
    relics::handle_active(&mut world, 1, &MOLRANG_ENHANCED.to_le_bytes());
    assert_eq!(
        ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_ACTIVE_INFO)[0],
        [MOLRANG_ENHANCED.to_le_bytes(), 0i32.to_le_bytes()].concat()
    );
    assert_eq!(
        player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, 0),
        MOLRANG_ENHANCED
    );
    // Level 0 + 1, in the book, and out of the unstored map.
    assert_eq!(book_skill(&world, 50702), Some(1));
    assert_eq!(option_skill(&world, 50702), None);

    // An unknown relic does nothing.
    relics::handle_active(&mut world, 1, &9999i32.to_le_bytes());
    assert!(drain(&mut rx).is_empty());
    assert_eq!(
        player_var_int(&world, PLAYER, relics::ACTIVE_RELIC, 0),
        MOLRANG_ENHANCED
    );
}

#[test]
fn the_summon_and_compound_chances() {
    let (mut world, mut rx) = relic_world();
    drain(&mut rx);
    relics::handle_summon_list(&mut world, 1);
    assert_eq!(
        ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_SUMMON_LIST)[0],
        [2i32, 1, 0, 2, 0]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()
    );

    let prob =
        |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, kind: i32, value: i32| {
            let body = [kind.to_le_bytes(), value.to_le_bytes()].concat();
            relics::handle_prob_list(world, 1, &body);
            ex_bodies(&drain(rx), opcodes::EX_RELICS_PROB_LIST)
                .first()
                .map(|b| {
                    let mut r = PacketReader::new(&b[8..]);
                    let n = r.read_i32().unwrap();
                    (0..n)
                        .map(|_| (r.read_i32().unwrap(), r.read_i64().unwrap()))
                        .collect::<Vec<_>>()
                })
        };
    // Every relic summons; the mythic ones come first.
    let summon = prob(&mut world, &mut rx, 0, 0).unwrap();
    assert_eq!(summon.len(), 181);
    assert_eq!(summon[0], (96, 1));
    // Common compounds: the commons, then the enhanced ones.
    let common = prob(&mut world, &mut rx, 1, 1).unwrap();
    assert_eq!(common.len(), 30 + 35);
    assert_eq!(common[0], (MOLRANG, 1_015_380_000));
    assert!(common.contains(&(MOLRANG_ENHANCED, 678_860_000)));
    // No relic is graded NONE or MAX: Java throws and nothing is sent.
    assert!(prob(&mut world, &mut rx, 1, 0).is_none());
    assert!(prob(&mut world, &mut rx, 1, 7).is_none());
    assert!(prob(&mut world, &mut rx, 1, 9).is_none());
}

/// Molrang's coupon, and Aizen Kelsour's.
const MOLRANG_COUPON: i32 = 101269;
const AIZEN_COUPON: i32 = 102146;
const AIZEN: i32 = 9;

const RELIC_OPCODES: [i16; 7] = [
    opcodes::EX_RELICS_UPDATE_LIST,
    opcodes::EX_RELICS_COLLECTION_UPDATE,
    opcodes::EX_RELICS_COLLECTION_INFO,
    opcodes::EX_RELICS_COLLECTION_COMPLETE_ANNOUNCE,
    opcodes::EX_RELICS_LIST,
    opcodes::EX_RELICS_SUMMON_RESULT,
    opcodes::EX_RELICS_ANNOUNCE,
];

fn relic_subs(out: &[Vec<u8>]) -> Vec<i16> {
    out.iter()
        .filter(|p| p[0] == 0xFE)
        .map(|p| i16::from_le_bytes([p[1], p[2]]))
        .filter(|s| RELIC_OPCODES.contains(s))
        .collect()
}

fn ints(body: &[u8]) -> Vec<i32> {
    let mut r = PacketReader::new(body);
    std::iter::from_fn(|| r.read_i32()).collect()
}

fn held(world: &World) -> Vec<(i32, i32, i32)> {
    world
        .objects
        .get_component::<PlayerRelics>(&PLAYER)
        .unwrap()
        .relics
        .iter()
        .map(|r| (r.relic_id, r.level, r.count))
        .collect()
}

fn registered(world: &World) -> Vec<(i32, i32, i32)> {
    world
        .objects
        .get_component::<PlayerRelics>(&PLAYER)
        .unwrap()
        .collections
        .iter()
        .map(|c| (c.collection_id, c.relic_id, c.index))
        .collect()
}

fn has_summon_request(world: &World) -> bool {
    world
        .objects
        .has_component::<crate::model::components::player::RelicSummonRequest>(&PLAYER)
}

fn summon(world: &mut World, coupon: i32) {
    relics::handle_summon(world, 1, &coupon.to_le_bytes());
}

#[test]
fn a_window_coupon_summons_registers_and_stores() {
    let (mut world, mut rx, mut db_rx) = relic_world_with_db();
    give_item(&mut world, PLAYER, 9001, MOLRANG_COUPON, 2);
    drain(&mut rx);
    summon(&mut world, MOLRANG_COUPON);
    let out = drain(&mut rx);
    assert_eq!(inventory::count_of(&world, PLAYER, MOLRANG_COUPON), 1);
    assert_eq!(held(&world), [(MOLRANG, 0, 0)]);
    // Idol Doll I and the other collection wanting a common Molrang.
    assert_eq!(registered(&world)[0], (IDOL_DOLL_I, MOLRANG, 0));
    assert_eq!(registered(&world).len(), 2);
    assert_eq!(
        relic_subs(&out),
        [
            opcodes::EX_RELICS_UPDATE_LIST,
            opcodes::EX_RELICS_COLLECTION_UPDATE,
            opcodes::EX_RELICS_COLLECTION_INFO,
            opcodes::EX_RELICS_COLLECTION_INFO,
            opcodes::EX_RELICS_LIST,
            opcodes::EX_RELICS_SUMMON_RESULT,
        ],
        "no announce with RelicAnnounceOnlyABGrade's Java default"
    );
    assert_eq!(
        ints(&ex_bodies(&out, opcodes::EX_RELICS_UPDATE_LIST)[0]),
        [1, MOLRANG, 0, 0]
    );
    assert!(ex_bodies(&out, opcodes::EX_RELICS_COLLECTION_UPDATE)[0].is_empty());
    let result = &ex_bodies(&out, opcodes::EX_RELICS_SUMMON_RESULT)[0];
    assert_eq!(result[0], 1);
    assert_eq!(ints(&result[1..]), [MOLRANG_COUPON, 1, MOLRANG]);
    assert_eq!(option_skill(&world, 50702), Some(1));
    assert!(has_summon_request(&world));
    let stores: Vec<_> = drain_db(&mut db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreRelics { rows, .. } => Some(("relics", rows.len())),
            db::DbCommand::StoreRelicCollections { rows, .. } => Some(("collections", rows.len())),
            _ => None,
        })
        .collect();
    assert_eq!(
        stores,
        [("collections", 1), ("collections", 2), ("relics", 1)]
    );

    // A second one counts up, and the relic's id being one of its
    // collections' ids reads as registered: no collection update.
    summon(&mut world, MOLRANG_COUPON);
    let out = drain(&mut rx);
    assert_eq!(held(&world), [(MOLRANG, 0, 1)]);
    assert_eq!(
        ints(&ex_bodies(&out, opcodes::EX_RELICS_UPDATE_LIST)[0]),
        [1, MOLRANG, 0, 1]
    );
    assert!(!relic_subs(&out).contains(&opcodes::EX_RELICS_COLLECTION_UPDATE));

    // The announce, with only A/B grades off.
    world.cfg.relic_system.announce_only_a_b_grade = false;
    give_item(&mut world, PLAYER, 9002, MOLRANG_COUPON, 1);
    summon(&mut world, MOLRANG_COUPON);
    let announce = &ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_ANNOUNCE)[0];
    let mut r = PacketReader::new(announce);
    assert_eq!(r.read_sized_string().as_deref(), Some("P4101"));
    assert_eq!(r.read_i32(), Some(MOLRANG));
}

#[test]
fn a_window_coupon_refuses() {
    let (mut world, mut rx) = relic_world();
    drain(&mut rx);
    summon(&mut world, 57);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER
    ));
    summon(&mut world, MOLRANG_COUPON);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::FAILURE_ALL_ITEMS_HAVE_DISAPPEARED
    ));
    give_item(&mut world, PLAYER, 9001, MOLRANG_COUPON, 1);
    set_account_var_int(&mut world, PLAYER, relics::UNCONFIRMED_RELICS_COUNT, 100);
    summon(&mut world, MOLRANG_COUPON);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::SUMMON_COMPOUND_IS_UNAVAILABLE_AS_YOU_HAVE_MORE_THAN_100_UNCONFIRMED_DOLLS
    ));
    assert_eq!(inventory::count_of(&world, PLAYER, MOLRANG_COUPON), 1);

    // A chance-roll coupon takes the coupon and, where Java never returns,
    // ends there.
    set_account_var_int(&mut world, PLAYER, relics::UNCONFIRMED_RELICS_COUNT, 0);
    give_item(&mut world, PLAYER, 9002, 101454, 1);
    summon(&mut world, 101454);
    assert_eq!(inventory::count_of(&world, PLAYER, 101454), 0);
    assert!(relic_subs(&drain(&mut rx)).is_empty());
    assert!(held(&world).is_empty());
    assert!(!has_summon_request(&world));
}

#[test]
fn the_relic_completing_a_collection_announces_the_last_one_wanting_it() {
    let (mut world, mut rx) = relic_world();
    // Idol Doll I lacks only Aizen Kelsour; so does Tower Owners I (7, 9,
    // 80, 115).
    let mut collections = idol_doll_i(5);
    for (index, relic_id) in [(0, 7), (2, 80), (3, 115)] {
        collections.push(RelicCollectionRow {
            collection_id: 25,
            relic_id,
            level: 0,
            index,
        });
    }
    set_relics(&mut world, vec![], collections);
    give_item(&mut world, PLAYER, 9001, AIZEN_COUPON, 1);
    drain(&mut rx);
    summon(&mut world, AIZEN_COUPON);
    let out = drain(&mut rx);
    let reg = registered(&world);
    assert!(reg.contains(&(IDOL_DOLL_I, AIZEN, 5)));
    assert!(reg.contains(&(25, AIZEN, 1)));
    assert_eq!(
        relic_subs(&out),
        [
            opcodes::EX_RELICS_UPDATE_LIST,
            opcodes::EX_RELICS_COLLECTION_UPDATE,
            opcodes::EX_RELICS_COLLECTION_INFO,
            opcodes::EX_RELICS_COLLECTION_INFO,
            opcodes::EX_RELICS_COLLECTION_COMPLETE_ANNOUNCE,
            opcodes::EX_RELICS_LIST,
            opcodes::EX_RELICS_SUMMON_RESULT,
        ]
    );
    let update = &ex_bodies(&out, opcodes::EX_RELICS_COLLECTION_UPDATE)[0];
    assert_eq!(ints(&update[..8]), [1, 25]);
    assert_eq!(update[8], 1);
    assert_eq!(ints(&update[9..]), [1, 1, AIZEN, 0]);
    assert_eq!(
        ints(&ex_bodies(&out, opcodes::EX_RELICS_COLLECTION_COMPLETE_ANNOUNCE)[0]),
        [25]
    );
    // Tower Owners I's option, not Idol Doll I's; both count for the power.
    assert!(has_option(&world, 96619));
    assert!(!has_option(&world, 96595));
    let cp = world.objects.get_component::<CombatPower>(&PLAYER).unwrap();
    assert_eq!(cp.relic_collection, 1);
}

#[test]
fn a_grade_coupon_rolls_a_grade_then_a_relic() {
    let (mut world, mut rx) = relic_world();
    // 100815: common 35, enhanced 30, ... A grade is taken when the roll
    // beats its chance: 10 misses common, 50 takes enhanced. Then the first
    // summonable enhanced relic.
    give_item(&mut world, PLAYER, 9001, 100815, 1);
    world.force_rolls([10, 50, 0]);
    drain(&mut rx);
    summon(&mut world, 100815);
    assert_eq!(held(&world), [(MOLRANG_ENHANCED, 0, 0)]);
    let result = &ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_SUMMON_RESULT)[0];
    assert_eq!(ints(&result[1..]), [100815, 1, MOLRANG_ENHANCED]);
}

#[test]
fn a_category_summon_pays_silently() {
    let (mut world, mut rx) = relic_world();
    let body = [1i32.to_le_bytes(), 0i32.to_le_bytes()].concat();
    // Category 1: 200 of 91663 for one relic.
    give_item(&mut world, PLAYER, 9001, 91663, 199);
    drain(&mut rx);
    relics::handle_id_summon(&mut world, 1, &body);
    let out = drain(&mut rx);
    assert!(relic_subs(&out).is_empty());
    assert!(
        !out.iter()
            .any(|p| sm_id(p) == sm_ids::INCORRECT_ITEM_COUNT_2)
    );
    give_item(&mut world, PLAYER, 9001, 91663, 1);
    world.force_roll(0);
    relics::handle_id_summon(&mut world, 1, &body);
    assert_eq!(inventory::count_of(&world, PLAYER, 91663), 0);
    assert_eq!(held(&world), [(MOLRANG, 0, 0)]);
    let result = &ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_SUMMON_RESULT)[0];
    assert_eq!(ints(&result[1..]), [1, 1, MOLRANG]);
    assert!(has_summon_request(&world));
    relics::handle_summon_close_ui(&mut world, 1);
    assert!(!has_summon_request(&world));
}

#[test]
fn a_bag_coupon_neither_stores_nor_lists() {
    let (mut world, mut rx, mut db_rx) = relic_world_with_db();
    give_item(&mut world, PLAYER, 9001, MOLRANG_COUPON, 2);
    drain(&mut rx);
    drain_db(&mut db_rx);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    let out = drain(&mut rx);
    assert_eq!(held(&world), [(MOLRANG, 0, 0)]);
    let subs = relic_subs(&out);
    assert!(subs.contains(&opcodes::EX_RELICS_SUMMON_RESULT));
    assert!(!subs.contains(&opcodes::EX_RELICS_LIST));
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreRelics { .. }))
    );
    // The open summon refuses the next one.
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert_eq!(inventory::count_of(&world, PLAYER, MOLRANG_COUPON), 1);
    relics::handle_summon_close_ui(&mut world, 1);
    items::handle_use_item(&mut world, 1, &use_item_body(9001));
    assert_eq!(held(&world), [(MOLRANG, 0, 1)]);

    // The logout stores them.
    store_and_remove_player(&mut world, PLAYER);
    let stored = drain_db(&mut db_rx).into_iter().find_map(|c| match c {
        db::DbCommand::StoreRelics { rows, .. } => Some(rows),
        _ => None,
    });
    assert_eq!(stored.map(|r| r.len()), Some(1));
}

#[test]
fn the_coupon_chances() {
    let (mut world, mut rx) = relic_world();
    drain(&mut rx);
    let body = [4i32.to_le_bytes(), MOLRANG_COUPON.to_le_bytes()].concat();
    relics::handle_prob_list(&mut world, 1, &body);
    let prob = &ex_bodies(&drain(&mut rx), opcodes::EX_RELICS_PROB_LIST)[0];
    let mut r = PacketReader::new(prob);
    assert_eq!(
        [r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32()],
        [Some(4), Some(MOLRANG_COUPON), Some(1), Some(MOLRANG)]
    );
    assert_eq!(r.read_i64(), Some(10_000_000_000));
    // An unknown coupon, and a chance-roll one with no chances: nothing.
    for coupon in [57i32, 101454] {
        let body = [4i32.to_le_bytes(), coupon.to_le_bytes()].concat();
        relics::handle_prob_list(&mut world, 1, &body);
        assert!(drain(&mut rx).is_empty());
    }
}
