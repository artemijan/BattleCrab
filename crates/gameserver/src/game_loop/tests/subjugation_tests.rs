//! Purge: points from a purge zone's kills, keys, the gacha and the list.

use super::*;
use crate::game_loop::character::subjugation;
use crate::model::components::player::{PURGE_LAST_CATEGORY, PurgeHolder, PurgePoints};
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
/// Silent Valley (category 2): Forgotten Face, 300 points.
const FORGOTTEN_FACE: i32 = 20968;

fn purge_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    crate::game_loop::character::vitality::set_vitality_points(&mut world, PLAYER, 10_000, true);
    (world, rx)
}

/// Forgotten Face's points now: doubled in the hot hours.
fn face_points(world: &World) -> i32 {
    let hour = ((commons::util::now_millis() / 3_600_000) % 24) as i32;
    let hot = world
        .data
        .subjugation
        .get(2)
        .unwrap()
        .hottimes
        .iter()
        .any(|&(a, b)| hour >= a && b > hour);
    if hot { 600 } else { 300 }
}

fn holder(world: &World, category: i32) -> Option<PurgeHolder> {
    world
        .objects
        .get_component::<PurgePoints>(&PLAYER)
        .and_then(|p| p.0.get(&category).copied())
}

fn set_holder(world: &mut World, category: i32, points: i32, keys: i32, remaining_keys: i32) {
    world
        .objects
        .get_component_mut::<PurgePoints>(&PLAYER)
        .unwrap()
        .0
        .insert(
            category,
            PurgeHolder {
                points,
                keys,
                remaining_keys,
            },
        );
}

fn i32_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

#[test]
fn the_first_kill_is_lost_and_the_second_counts() {
    let (mut world, mut rx) = purge_world();
    let points = face_points(&world);
    drain(&mut rx);
    subjugation::on_kill(&mut world, PLAYER, FORGOTTEN_FACE);
    let sidebar = find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_SIDEBAR).expect("sidebar");
    assert_eq!(
        (
            i32_at(&sidebar, 3),
            i32_at(&sidebar, 7),
            i32_at(&sidebar, 11)
        ),
        (2, 0, 0),
        "no key remains to earn, so the points read 0"
    );
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, PLAYER, PURGE_LAST_CATEGORY, 1),
        2
    );

    subjugation::on_kill(&mut world, PLAYER, FORGOTTEN_FACE);
    let h = holder(&world, 2).unwrap();
    assert_eq!((h.points(), h.keys, h.remaining_keys), (points, 0, 40));
}

#[test]
fn no_vitality_no_points() {
    let (mut world, _rx) = purge_world();
    crate::game_loop::character::vitality::set_vitality_points(&mut world, PLAYER, 0, true);
    subjugation::on_kill(&mut world, PLAYER, FORGOTTEN_FACE);
    assert!(holder(&world, 2).is_none());
    subjugation::on_kill(&mut world, PLAYER, 20001);
    assert!(holder(&world, 2).is_none());
}

#[test]
fn a_full_bar_turns_into_a_key() {
    let (mut world, _rx) = purge_world();
    set_holder(&mut world, 2, 999_900, 3, 37);
    subjugation::on_kill(&mut world, PLAYER, FORGOTTEN_FACE);
    let h = holder(&world, 2).unwrap();
    // The points are capped at a full bar first, so the overflow is lost.
    assert_eq!((h.points, h.keys, h.remaining_keys), (0, 4, 36));

    // At 40 keys the bar stays full.
    set_holder(&mut world, 2, 1_000_000, 40, 1);
    subjugation::on_kill(&mut world, PLAYER, FORGOTTEN_FACE);
    let h = holder(&world, 2).unwrap();
    assert_eq!((h.points, h.keys), (1_000_000, 40));
}

#[test]
fn the_gacha_spends_keys_and_adena() {
    let (mut world, mut rx) = purge_world();
    set_holder(&mut world, 2, 5_000, 3, 38);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 40_000);
    let body: Vec<u8> = [2i32, 2].into_iter().flat_map(i32::to_le_bytes).collect();
    // 40000 adena is not more than the fee.
    drain(&mut rx);
    subjugation::handle_gacha(&mut world, 1, &body);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_GACHA).is_none());

    give_item(&mut world, PLAYER, 0x7300_0002, 57, 1);
    subjugation::handle_gacha(&mut world, 1, &body);
    let ui = find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_GACHA_UI);
    assert_eq!(ui.map(|p| (i32_at(&p, 3), i32_at(&p, 7))), Some((2, 1)));
    assert_eq!(
        crate::game_loop::character::inventory::count_of(&world, PLAYER, 57),
        1
    );
    let h = holder(&world, 2).unwrap();
    assert_eq!((h.points, h.keys, h.remaining_keys), (5_000, 1, 0));
    assert_eq!(h.points(), 0, "the gacha's holder keeps no remaining keys");
    let won: i64 = world
        .data
        .subjugation
        .gacha(2)
        .unwrap()
        .iter()
        .map(|&(id, _)| crate::game_loop::character::inventory::count_of(&world, PLAYER, id))
        .sum();
    assert_eq!(won, 2);

    // Two keys wanted, one held.
    give_item(&mut world, PLAYER, 0x7300_0003, 57, 100_000);
    drain(&mut rx);
    subjugation::handle_gacha(&mut world, 1, &body);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_GACHA).is_none());
}

#[test]
fn the_list_fills_in_the_remaining_keys() {
    let (mut world, mut rx) = purge_world();
    set_holder(&mut world, 2, 300, 0, 0);
    set_holder(&mut world, 5, 7_000, 2, 30);
    drain(&mut rx);
    subjugation::handle_list(&mut world, 1);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_LIST).expect("list");
    let ints: Vec<i32> = pkt[3..]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(ints, [2, 2, 0, 0, 40, 5, 7_000, 2, 30]);
    assert_eq!(holder(&world, 2).unwrap().points(), 300);
}

#[test]
fn the_store_writes_the_points_before_filling_in_the_remaining_keys() {
    let (mut world, _rx) = purge_world();
    set_holder(&mut world, 2, 300, 0, 0);
    let save = crate::game_loop::net::build_save_data(&world, PLAYER).unwrap();
    assert_eq!(
        save.purge,
        [crate::db::PurgeRow {
            category: 2,
            points: 0,
            keys: 0,
            remaining_keys: 40,
        }]
    );
    crate::game_loop::net::store_player_now(&mut world, PLAYER);
    assert_eq!(holder(&world, 2).unwrap().points(), 300);
}

// ---------------------------------------------------------------------------
// The ranking and the Sunday rewards
// ---------------------------------------------------------------------------

use crate::game_loop::upkeep::purge_ranking;

/// 2026-11-01 at noon, a Sunday.
const SUNDAY_NOON: i64 = 20_758 * 86_400_000 + 12 * 3_600_000;

fn ranked_world() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _, db_rx, _) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    for (name, id) in [("alpha", 5001), ("beta", 5002), ("gamma", 5003)] {
        world.char_ids_by_name.insert(name.into(), id);
    }
    // Category 2: three others around the player; category 5: the player.
    purge_ranking::on_loaded(
        &mut world,
        vec![
            (
                2,
                vec![
                    (5001, 4_000_000),
                    (PLAYER, 2_500_000),
                    (5002, 2_000_000),
                    (5003, 10),
                ],
            ),
            (5, vec![(PLAYER, 300)]),
        ],
    );
    (world, rx, db_rx)
}

#[test]
fn the_ranking_lists_the_top_and_the_player() {
    let (mut world, mut rx, _db) = ranked_world();
    drain(&mut rx);
    purge_ranking::handle_ranking(&mut world, 1, &2i32.to_le_bytes());
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_RANKING).expect("ranking");
    let mut expected = vec![0xFE];
    expected.extend(opcodes::EX_SUBJUGATION_RANKING.to_le_bytes());
    expected.extend(4i32.to_le_bytes());
    for (rank, (name, points)) in [
        ("alpha", 4_000_000i32),
        ("P4001", 2_500_000),
        ("beta", 2_000_000),
        ("gamma", 10),
    ]
    .into_iter()
    .enumerate()
    {
        expected.extend((name.len() as i16).to_le_bytes());
        expected.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        expected.extend(points.to_le_bytes());
        expected.extend((rank as i32 + 1).to_le_bytes());
    }
    expected.extend(2i32.to_le_bytes());
    expected.extend(2_500_000i32.to_le_bytes());
    expected.extend(2i32.to_le_bytes());
    assert_eq!(pkt, expected);

    assert_eq!(purge_ranking::player_rating(&world, 3, PLAYER), (0, 0));
}

#[test]
fn sunday_mails_the_top_five_and_clears_the_online_winner() {
    let (mut world, mut rx, mut db_rx) = ranked_world();
    set_holder(&mut world, 2, 500, 2, 30);
    set_holder(&mut world, 5, 300, 0, 40);
    drain(&mut rx);
    drain_db(&mut db_rx);
    purge_ranking::update(&mut world, SUNDAY_NOON);

    let mut mails: Vec<(i32, i64)> = world
        .mail
        .messages
        .values()
        .filter(|m| m.mail_type == crate::model::mail::MailType::PurgeReward)
        .map(|m| {
            let attached = world.mail.attachments.get(&m.id).unwrap();
            let item = &attached.items()[0];
            (m.receiver_id, item.count)
        })
        .collect();
    mails.sort_unstable();
    assert_eq!(
        mails,
        [
            (PLAYER, 4), // second in category 2
            (PLAYER, 5), // first in category 5
            (5001, 5),
            (5002, 3),
            (5003, 2)
        ]
    );
    assert!(
        world
            .objects
            .get_component::<PurgePoints>(&PLAYER)
            .unwrap()
            .0
            .is_empty(),
        "every category goes"
    );
    let sidebar = find_ex_opcode(&mut rx, opcodes::EX_SUBJUGATION_SIDEBAR).expect("sidebar");
    assert_eq!(&sidebar[3..15], &[0; 12]);
    let commands = drain_db(&mut db_rx);
    let deleted = commands
        .iter()
        .filter(|c| matches!(c, db::DbCommand::DeletePurgeRow { .. }))
        .count();
    assert_eq!(deleted, 5);
    assert!(matches!(
        commands.last(),
        Some(db::DbCommand::LoadPurgeRanking)
    ));
    assert!(world.purge_ranking.is_empty(), "until the reload lands");

    // Within the week: nothing more, whatever the ranking.
    purge_ranking::on_loaded(&mut world, vec![(2, vec![(5001, 10)])]);
    purge_ranking::update(&mut world, SUNDAY_NOON + 3_600_000);
    let count = world
        .mail
        .messages
        .values()
        .filter(|m| m.mail_type == crate::model::mail::MailType::PurgeReward)
        .count();
    assert_eq!(count, 5);
}

#[test]
fn other_days_mail_nobody() {
    let (mut world, _rx, _db) = ranked_world();
    purge_ranking::update(&mut world, SUNDAY_NOON + 86_400_000);
    assert!(world.mail.messages.is_empty());
    assert!(!world.global_vars.contains_key("PURGE_REWARD_TIME"));
}

// ---------------------------------------------------------------------------
// Yand
// ---------------------------------------------------------------------------

#[test]
fn yand_lets_a_character_in_free_once() {
    let (mut world, mut rx) = purge_world();
    const YAND_OID: i32 = 0x6000_0001;
    add_test_npc(
        &mut world, YAND_OID, 34327, "Folk", 70, 78000, 148000, -3500,
    );
    let bypass = bypass_body(&format!("npc_{YAND_OID}_Script Yand GoToInsideMorgos"));
    handle_request_bypass_to_server(&mut world, 1, &bypass);
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, PLAYER, "MORGOS_MILITARY_FREE", 1),
        0
    );
    let (x, y, _) = crate::game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    assert_eq!((x, y), (146915, -82589));

    // The daily reset clears the account's variable, not the character's.
    crate::scripts::yand::on_daily_reset(&mut world);
    // A Yand where the player now stands.
    add_test_npc(
        &mut world,
        YAND_OID + 1,
        34327,
        "Folk",
        70,
        146915,
        -82589,
        -5128,
    );
    let bypass = bypass_body(&format!(
        "npc_{}_Script Yand GoToInsideMorgos",
        YAND_OID + 1
    ));
    drain(&mut rx);
    handle_request_bypass_to_server(&mut world, 1, &bypass);
    let html = served_html(&mut rx).expect("html");
    assert!(html.contains("Scroll of Escape: Morgos"), "{html}");
}
