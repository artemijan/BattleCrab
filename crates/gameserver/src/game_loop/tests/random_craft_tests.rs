//! Random craft: extraction, refresh, make, locking, the slot chances and
//! the store's row.

use super::*;
use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::data::random_craft_data::RandomCraftDeck;
use crate::game_loop::character::{inventory, random_craft};
use crate::model::components::player::{RandomCraft, RandomCraftSlot};
use crate::network::server_packets::{opcodes, sm_ids};
use commons::network::PacketReader;

const PLAYER: i32 = 4301;
const BAIUM: i32 = 92408;
const ZAKEN: i32 = 92404;
const QUEEN_ANT: i32 = 92421;
const CORE: i32 = 92405;
const ORFEN: i32 = 92407;
const POTIONS: i32 = 91912;

fn craft_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x5000_0000..0x5000_0100;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn rc(world: &World) -> &RandomCraft {
    world.objects.get_component::<RandomCraft>(&PLAYER).unwrap()
}

fn rc_mut(world: &mut World) -> &mut RandomCraft {
    world
        .objects
        .get_component_mut::<RandomCraft>(&PLAYER)
        .unwrap()
}

fn slot(item_id: i32, locked: bool, lock_left: i32) -> RandomCraftSlot {
    RandomCraftSlot {
        item_id,
        count: 1,
        locked,
        lock_left,
    }
}

fn ex_bodies(out: &[Vec<u8>], sub: i16) -> Vec<Vec<u8>> {
    out.iter()
        .filter(|p| is_ex(p, sub))
        .map(|p| p[3..].to_vec())
        .collect()
}

/// `ExCraftInfo`'s full points, points and Sayha flag.
fn craft_info(body: &[u8]) -> (i32, i32, u8) {
    let mut r = PacketReader::new(body);
    (
        r.read_i32().unwrap(),
        r.read_i32().unwrap(),
        r.read_u8().unwrap(),
    )
}

fn extract_body(items: &[(i32, i64)]) -> Vec<u8> {
    let mut b = (items.len() as i32).to_le_bytes().to_vec();
    for &(oid, count) in items {
        b.extend(oid.to_le_bytes());
        b.extend(count.to_le_bytes());
    }
    b
}

#[test]
fn extraction_earns_points_and_a_full_point() {
    let (mut world, mut rx) = craft_world();
    give_item(&mut world, PLAYER, 900_001, ADENA_ID, 1_000);
    give_item(&mut world, PLAYER, 900_002, 40, 1); // Leather Boots: 2,090 points, 42 adena
    rc_mut(&mut world).points = 19_999_000;
    drain(&mut rx);
    random_craft::handle_extract(
        &mut world,
        1,
        &extract_body(&[(900_002, 1), (900_099, 1), (900_002, 1)]),
    );
    let out = drain(&mut rx);
    assert_eq!(
        (
            rc(&world).full_points,
            rc(&world).points,
            rc(&world).sayha_roll
        ),
        (1, 1_090, true)
    );
    assert_eq!(inventory::adena(&world, PLAYER), 958);
    assert_eq!(inventory::count_of(&world, PLAYER, 40), 0);
    assert!(has_sm(&out, sm_ids::CRAFT_POINTS_S1));
    // Once from the points, once after.
    let infos = ex_bodies(&out, opcodes::EX_CRAFT_INFO);
    assert_eq!(infos.len(), 2);
    assert_eq!(craft_info(&infos[1]), (1, 1_090, 1));
    // One for the missing item, one at the end.
    assert_eq!(ex_bodies(&out, opcodes::EX_CRAFT_EXTRACT).len(), 2);
}

#[test]
fn full_points_cap_at_99_and_pin_the_points() {
    let (mut world, mut rx) = craft_world();
    rc_mut(&mut world).full_points = 98;
    random_craft::add_craft_points(&mut world, PLAYER, 60_000_000);
    assert_eq!(
        (rc(&world).full_points, rc(&world).points),
        (99, 20_000_000)
    );
    let out = drain(&mut rx);
    assert_eq!(
        craft_info(&ex_bodies(&out, opcodes::EX_CRAFT_INFO)[0]),
        (99, 20_000_000, 1)
    );
}

#[test]
fn a_refresh_spends_a_point_keeps_the_locked_and_skips_the_listed() {
    let (mut world, mut rx) = craft_world();
    give_item(&mut world, PLAYER, 900_001, ADENA_ID, 60_000);
    {
        let rc = rc_mut(&mut world);
        rc.full_points = 1;
        rc.sayha_roll = true;
        rc.rewards = vec![
            slot(BAIUM, true, 1),
            slot(0, false, 0),
            slot(0, false, 0),
            slot(0, false, 0),
            slot(0, false, 0),
        ];
    }
    world.random_craft_deck = RandomCraftDeck {
        order: vec![BAIUM, ZAKEN, QUEEN_ANT, CORE, ORFEN, POTIONS],
        index: -1,
    };
    // Four slots to fill; every roll beats every chance, and Baium's draw
    // is listed and retried.
    world.force_rolls([0; 5]);
    drain(&mut rx);
    random_craft::handle_refresh(&mut world, 1, &[]);
    assert_eq!(world.forced_rolls_len(), 0);
    let ids: Vec<i32> = rc(&world).rewards.iter().map(|s| s.item_id).collect();
    assert_eq!(ids, [BAIUM, ZAKEN, QUEEN_ANT, CORE, ORFEN]);
    assert_eq!(rc(&world).rewards[0], slot(BAIUM, false, 0));
    assert_eq!(rc(&world).rewards[1], slot(ZAKEN, false, 20));
    assert_eq!((rc(&world).full_points, rc(&world).sayha_roll), (0, false));
    assert_eq!(inventory::adena(&world, PLAYER), 10_000);
    assert_eq!(inventory::count_of(&world, PLAYER, 91641), 2);
    let out = drain(&mut rx);
    let infos = ex_bodies(&out, opcodes::EX_CRAFT_INFO);
    assert_eq!(infos.len(), 2);
    assert_eq!(
        craft_info(&infos[0]),
        (1, 0, 1),
        "sent before the point goes"
    );
    assert_eq!(craft_info(&infos[1]), (0, 0, 0));
    assert_eq!(ex_bodies(&out, opcodes::EX_CRAFT_RANDOM_REFRESH).len(), 1);
    assert_eq!(ex_bodies(&out, opcodes::EX_CRAFT_RANDOM_INFO).len(), 1);

    // No full point: nothing.
    random_craft::handle_refresh(&mut world, 1, &[]);
    assert!(drain(&mut rx).is_empty());
    assert_eq!(inventory::adena(&world, PLAYER), 10_000);
}

#[test]
fn a_make_gives_one_and_a_make_on_the_emptied_list_holds_the_request() {
    let (mut world, mut rx) = craft_world();
    give_item(&mut world, PLAYER, 900_001, ADENA_ID, 1_000_000);
    {
        let rc = rc_mut(&mut world);
        rc.full_points = 5;
        rc.rewards = vec![
            slot(ZAKEN, false, 20),
            slot(QUEEN_ANT, false, 20),
            slot(BAIUM, false, 20),
            slot(CORE, false, 20),
            slot(ORFEN, false, 20),
        ];
    }
    world.force_roll(2);
    drain(&mut rx);
    random_craft::handle_make(&mut world, 1, &[]);
    assert_eq!(inventory::count_of(&world, PLAYER, BAIUM), 1);
    assert!(rc(&world).rewards.is_empty());
    assert_eq!(inventory::adena(&world, PLAYER), 700_000);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, opcodes::EX_ITEM_ANNOUNCE)));
    let made = &ex_bodies(&out, opcodes::EX_CRAFT_RANDOM_MAKE)[0];
    let mut r = PacketReader::new(made);
    r.read_u8();
    r.read_i16();
    assert_eq!(r.read_i32(), Some(BAIUM));

    // The list is empty: the fee goes, and the request stays held.
    world.force_roll(0);
    random_craft::handle_make(&mut world, 1, &[]);
    assert_eq!(inventory::adena(&world, PLAYER), 400_000);
    assert!(rc(&world).request_held);
    random_craft::handle_refresh(&mut world, 1, &[]);
    assert_eq!(
        (inventory::adena(&world, PLAYER), rc(&world).full_points),
        (400_000, 5)
    );
}

#[test]
fn locking_costs_more_each_slot_up_to_three() {
    let (mut world, mut rx) = craft_world();
    give_item(&mut world, PLAYER, 900_001, LCOIN_ID, 2_500);
    rc_mut(&mut world).rewards = vec![
        slot(ZAKEN, false, 20),
        slot(QUEEN_ANT, false, 20),
        slot(BAIUM, false, 20),
    ];
    let lock = |world: &mut World, id: i32| {
        random_craft::handle_lock_slot(world, 1, &id.to_le_bytes());
    };
    lock(&mut world, 0);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 2_400);
    // A locked slot locks again, at the next price.
    lock(&mut world, 0);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 1_900);
    // Past the list: nothing.
    lock(&mut world, 3);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 1_900);
    lock(&mut world, 1);
    lock(&mut world, 2);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 400);
    assert_eq!(rc(&world).rewards[0], slot(ZAKEN, true, 20));
    assert_eq!(rc(&world).rewards[1], slot(QUEEN_ANT, true, 20));
    // Three locked: refused.
    rc_mut(&mut world).rewards[0].locked = true;
    drain(&mut rx);
    lock(&mut world, 2);
    assert_eq!(inventory::count_of(&world, PLAYER, LCOIN_ID), 400);
    assert!(ex_bodies(&drain(&mut rx), opcodes::EX_CRAFT_RANDOM_LOCK_SLOT).is_empty());
}

#[test]
fn the_slot_chances_truncate_and_answer_with_the_system_off() {
    let (mut world, mut rx) = craft_world();
    world.cfg.random_craft.enabled = false;
    rc_mut(&mut world).rewards = vec![slot(BAIUM, false, 20), slot(93242, false, 20)];
    drain(&mut rx);
    random_craft::handle_slot_prob_list(&mut world, 1, &1i32.to_le_bytes());
    random_craft::handle_slot_prob_list(&mut world, 1, &4i32.to_le_bytes());
    let out = ex_bodies(&drain(&mut rx), opcodes::EX_CRAFT_SLOT_PROB_LIST);
    assert_eq!(out.len(), 1);
    let mut r = PacketReader::new(&out[0]);
    assert_eq!(
        (r.read_i32(), r.read_i32(), r.read_i32()),
        (Some(1), Some(1), Some(93242))
    );
    assert_eq!((r.read_i64(), r.read_i32()), (Some(1), Some(12_000_000)));
    // The other requests are off.
    random_craft::handle_info(&mut world, 1, &[]);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn the_row_fills_missing_slots_with_twenty_refreshes() {
    let (mut world, _rx) = craft_world();
    rc_mut(&mut world).rewards = vec![slot(BAIUM, true, 3)];
    let row = random_craft::row(rc(&world));
    assert_eq!(row.slots[0], (BAIUM, 1, true, 3));
    assert_eq!(row.slots[4], (0, 0, false, 20));
}

#[test]
fn the_craft_points_skill_adds_points_with_the_system_off() {
    let (mut world, mut rx) = craft_world();
    world.cfg.random_craft.enabled = false;
    // Craft Points +100.
    let skill = world.data.skill_data.get(40075, 1).cloned().unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    assert_eq!(rc(&world).points, 100);
    assert!(has_sm(&drain(&mut rx), sm_ids::CRAFT_POINTS_S1));
}
