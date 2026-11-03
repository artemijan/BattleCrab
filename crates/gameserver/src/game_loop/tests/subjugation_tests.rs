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
