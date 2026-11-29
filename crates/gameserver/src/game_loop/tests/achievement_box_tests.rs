//! The achievement box: points, boxes, opening, skipping, rewards, slots,
//! the PvP season and the store's row.

use super::*;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::{achievement_box, inventory};
use crate::model::components::player::{AchievementBox, AchievementBoxState, AchievementBoxType};
use crate::network::server_packets::opcodes;
use commons::network::PacketReader;

const PLAYER: i32 = 4401;

use AchievementBoxState as S;
use AchievementBoxType as T;

fn box_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_0100;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn ab(world: &World) -> &AchievementBox {
    world
        .objects
        .get_component::<AchievementBox>(&PLAYER)
        .unwrap()
}

fn ab_mut(world: &mut World) -> &mut AchievementBox {
    world
        .objects
        .get_component_mut::<AchievementBox>(&PLAYER)
        .unwrap()
}

fn updates(out: &[Vec<u8>]) -> usize {
    out.iter()
        .filter(|p| is_ex(p, opcodes::EX_STEADY_ALL_BOX_UPDATE))
        .count()
}

fn open_box_body(slot: i32, fee: i64) -> Vec<u8> {
    let mut b = slot.to_le_bytes().to_vec();
    b.extend(fee.to_le_bytes());
    b
}

#[test]
fn a_character_with_no_row_has_one_empty_slot() {
    let (world, _rx) = box_world();
    assert_eq!(ab(&world).owned, 1);
    assert_eq!(ab(&world).boxes, [(S::Available, T::Locked)]);
    let row = achievement_box::row(&world, PLAYER).unwrap();
    assert_eq!(row.slots, [(1, 0), (0, 0), (0, 0), (0, 0)]);
}

#[test]
fn monster_points_drop_a_box_or_stay_at_the_target() {
    let (mut world, mut rx) = box_world();
    ab_mut(&mut world).monster_points = 998;
    achievement_box::add_points(&mut world, PLAYER, 1);
    assert_eq!(ab(&world).monster_points, 999);
    world.force_roll(11);
    drain(&mut rx);
    achievement_box::add_points(&mut world, PLAYER, 1);
    assert_eq!(ab(&world).monster_points, 0);
    assert_eq!(ab(&world).boxes[0], (S::Open, T::Box12h));
    assert_eq!(updates(&drain(&mut rx)), 1);
    // The one slot is full: the points wait at the target.
    ab_mut(&mut world).monster_points = 999;
    achievement_box::add_points(&mut world, PLAYER, 1);
    assert_eq!(ab(&world).monster_points, 1000);
}

#[test]
fn the_pvp_box_comes_with_the_kill_after_the_target() {
    let (mut world, _rx) = box_world();
    ab_mut(&mut world).pvp_points = 4;
    achievement_box::add_pvp_points(&mut world, PLAYER, 1);
    assert_eq!(ab(&world).pvp_points, 5);
    assert_eq!(ab(&world).boxes[0].0, S::Available);
    world.force_roll(100);
    achievement_box::add_pvp_points(&mut world, PLAYER, 1);
    assert_eq!(ab(&world).pvp_points, 0);
    assert_eq!(ab(&world).boxes[0], (S::Open, T::Box2h));
}

#[test]
fn a_box_opens_on_the_load_after_its_time_and_gives_its_reward() {
    let (mut world, mut rx) = box_world();
    ab_mut(&mut world).boxes[0] = (S::Open, T::Box2h);
    let before = commons::util::now_millis();
    achievement_box::handle_open_box(&mut world, 1, &open_box_body(1, 0));
    assert_eq!(ab(&world).boxes[0].0, S::UnlockInProgress);
    assert_eq!(ab(&world).pending_slot, 1);
    let open_time = ab(&world).open_time;
    assert!(
        open_time >= before + 7_200_000 && open_time <= commons::util::now_millis() + 7_200_000
    );
    // Not yet.
    achievement_box::handle_load(&mut world, 1, &[]);
    assert_eq!(ab(&world).boxes[0].0, S::UnlockInProgress);
    ab_mut(&mut world).open_time = before - 1;
    drain(&mut rx);
    achievement_box::handle_load(&mut world, 1, &[]);
    assert_eq!(ab(&world).boxes[0], (S::ReceiveReward, T::Box2h));
    assert_eq!((ab(&world).pending_slot, ab(&world).open_time), (0, 0));
    assert_eq!(updates(&drain(&mut rx)), 2);

    // A roll under 3 gives a rare item, 72084 on.
    world.force_rolls([1, 5]);
    achievement_box::handle_get_reward(&mut world, 1, &1i32.to_le_bytes());
    assert_eq!(inventory::count_of(&world, PLAYER, 72089), 1);
    assert_eq!(ab(&world).boxes[0], (S::Available, T::Locked));
    let out = drain(&mut rx);
    let reward = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_STEADY_BOX_REWARD))
        .unwrap();
    let mut r = PacketReader::new(&reward[3..]);
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_i64()),
        (Some(1), Some(72089), Some(1))
    );
    // Taken: nothing more.
    achievement_box::handle_get_reward(&mut world, 1, &1i32.to_le_bytes());
    assert_eq!(inventory::count_of(&world, PLAYER, 72089), 1);
}

#[test]
fn opening_marks_even_an_empty_slot_and_one_box_opens_at_a_time() {
    let (mut world, _rx) = box_world();
    achievement_box::handle_open_box(&mut world, 1, &open_box_body(1, 0));
    assert_eq!((ab(&world).pending_slot, ab(&world).open_time), (1, 0));
    ab_mut(&mut world).boxes[0] = (S::Open, T::Box6h);
    ab_mut(&mut world).open_time = 1;
    achievement_box::handle_open_box(&mut world, 1, &open_box_body(1, 0));
    assert_eq!(ab(&world).boxes[0].0, S::Open);
}

#[test]
fn skipping_charges_the_named_coins_for_any_owned_slot() {
    let (mut world, _rx) = box_world();
    give_item(&mut world, PLAYER, 900_001, LCOIN_ID, 300);
    // Even the empty slot is skipped to its (empty) reward.
    achievement_box::handle_open_box(&mut world, 1, &open_box_body(1, 7));
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 293);
    assert_eq!(ab(&world).boxes[0], (S::ReceiveReward, T::Locked));
    // Its reward is nothing, and empties it.
    world.force_roll(0);
    achievement_box::handle_get_reward(&mut world, 1, &1i32.to_le_bytes());
    assert_eq!(ab(&world).boxes[0], (S::Available, T::Locked));
    // Past the slots owned: nothing.
    achievement_box::handle_open_box(&mut world, 1, &open_box_body(2, 7));
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 293);
}

#[test]
fn slots_are_bought_in_order() {
    let (mut world, _rx) = box_world();
    give_item(&mut world, PLAYER, 900_001, ADENA_ID, 100_000_000);
    give_item(&mut world, PLAYER, 900_002, LCOIN_ID, 2_000);
    achievement_box::handle_open_slot(&mut world, 1, &3i32.to_le_bytes());
    assert_eq!(ab(&world).owned, 1);
    achievement_box::handle_open_slot(&mut world, 1, &2i32.to_le_bytes());
    assert_eq!(ab(&world).owned, 2);
    assert_eq!(inventory::adena(&world, PLAYER), 0);
    achievement_box::handle_open_slot(&mut world, 1, &3i32.to_le_bytes());
    assert_eq!(ab(&world).owned, 3);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 0);
    assert_eq!(ab(&world).boxes.len(), 3);
    // Not enough for the fourth.
    achievement_box::handle_open_slot(&mut world, 1, &4i32.to_le_bytes());
    assert_eq!(ab(&world).owned, 3);
}

#[test]
fn the_pvp_season_ends_on_the_first_at_six_keeping_the_minutes() {
    let at = |y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64| {
        commons::util::days_from_civil(y, m, d) * 86_400_000 + (h * 3600 + mi * 60 + s) * 1000
    };
    let now = at(2026, 11, 3, 10, 15, 30) + 250;
    assert_eq!(
        i64::from(achievement_box::pvp_end_date(now)),
        at(2026, 12, 1, 6, 15, 30) / 1000
    );
    let now = at(2026, 12, 1, 5, 0, 0);
    assert_eq!(
        i64::from(achievement_box::pvp_end_date(now)),
        at(2026, 12, 1, 6, 0, 0) / 1000
    );
    let now = at(2026, 12, 9, 7, 0, 0);
    assert_eq!(
        i64::from(achievement_box::pvp_end_date(now)),
        at(2027, 1, 1, 6, 0, 0) / 1000
    );
}

#[test]
fn the_ui_init_wraps_the_time_left_and_the_box_off_does_nothing() {
    let (mut world, _rx) = box_world();
    let now = 1_800_000_000_123;
    let packet = achievement_box::ui_init_packet(&world, ab(&world), now);
    let tail = i32::from_le_bytes(packet[packet.len() - 4..].try_into().unwrap());
    assert_eq!(tail, ((-now) as i32 / 1000).max(0));
    world.cfg.achievement_box.enabled = false;
    achievement_box::add_points(&mut world, PLAYER, 5);
    assert_eq!(ab(&world).monster_points, 0);
    assert!(achievement_box::row(&world, PLAYER).is_none());
}
