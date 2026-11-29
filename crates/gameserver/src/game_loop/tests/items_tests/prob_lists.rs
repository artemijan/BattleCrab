//! The probability windows (0x2B0, 0x2B3, 0x2B5, 0x2B6) on the dist data.

use super::*;
use crate::data::item_data::template::CapsuledItem;

const PLAYER: i32 = 9854;

fn prob_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4600_0000..0x4600_0100;
    let rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    (world, rx)
}

fn ask(world: &mut World, op: u16, ints: &[i32]) {
    let body: Vec<u8> = ints.iter().flat_map(|v| v.to_le_bytes()).collect();
    on_packet(world, 1, ex_packet(op, &body));
}

fn find(out: &[Vec<u8>], sub: i16) -> Option<Vec<u8>> {
    out.iter().find(|p| is_ex(p, sub)).cloned()
}

fn int_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn long_at(p: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(p[at..at + 8].try_into().unwrap())
}

/// A box lists its sure products apart from the rolled ones, with their
/// minimum count and enchant.
#[test]
fn the_box_list_splits_sure_and_rolled_products() {
    let (mut world, mut rx) = prob_world();
    let mut t = world.data.item_data.get(49788).unwrap().clone();
    t.capsuled_items = vec![
        CapsuledItem {
            item_id: 1060,
            min: 2,
            max: 5,
            chance: 100_000,
            ..Default::default()
        },
        CapsuledItem {
            item_id: 69,
            min: 1,
            max: 1,
            chance: 50_000,
            min_enchant: 3,
            max_enchant: 5,
        },
    ];
    world.data.item_data.insert_for_test(t);
    ask(
        &mut world,
        cp::ex_opcodes::EX_CREATE_ITEM_PROB_LIST,
        &[49788],
    );
    let p = find(&drain(&mut rx), 0x396).unwrap();
    assert_eq!(int_at(&p, 3), 49788);
    assert_eq!(int_at(&p, 7), 1);
    assert_eq!(
        (int_at(&p, 11), int_at(&p, 15), long_at(&p, 19)),
        (1060, 0, 2)
    );
    assert_eq!(int_at(&p, 35), 1);
    assert_eq!(
        (int_at(&p, 39), int_at(&p, 43), long_at(&p, 47)),
        (69, 3, 1)
    );
    assert_eq!(int_at(&p, 63), 0, "the empty multi list");
    assert_eq!(p.len(), 67);
}

/// The variation list needs the target in the bag, then lists each group's
/// options in id order.
#[test]
fn the_variation_list_lists_every_group() {
    let (mut world, mut rx) = prob_world();
    world.data.variations = crate::data::VariationData::load_from(crate::data::DIST_GAME);
    ask(
        &mut world,
        cp::ex_opcodes::EX_VARIATION_PROB_LIST,
        &[94185, 69],
    );
    assert!(find(&drain(&mut rx), 0x399).is_none(), "not held");
    inventory::add_inventory_item(&mut world, PLAYER, 69, 1).unwrap();
    drain(&mut rx);
    ask(
        &mut world,
        cp::ex_opcodes::EX_VARIATION_PROB_LIST,
        &[94185, 69],
    );
    let p = find(&drain(&mut rx), 0x399).unwrap();
    let v = world.data.variations.variation(94185, 69).unwrap();
    let groups: Vec<Vec<(i32, f64)>> = (0..3).map(|o| v.option_chances(o)).collect();
    let total: usize = groups.iter().map(Vec::len).sum();
    assert!(total > 0);
    assert_eq!(int_at(&p, 19) as usize, total);
    let first = groups.iter().position(|g| !g.is_empty()).unwrap();
    let (id, chance) = groups[first][0];
    assert_eq!(int_at(&p, 23), first as i32 + 1);
    assert_eq!(int_at(&p, 27), id);
    assert_eq!(long_at(&p, 31), (chance * 1_000_000.0) as i64);
}

/// The upgrade list answers a known upgrade's chances, nothing otherwise.
#[test]
fn the_upgrade_list_answers_a_known_upgrade() {
    let (mut world, mut rx) = prob_world();
    world.data.equipment_upgrade_normal =
        crate::data::equipment_upgrade_normal_data::EquipmentUpgradeNormalData::load_from(
            crate::data::DIST_GAME,
        );
    let (&id, holder) = world
        .data
        .equipment_upgrade_normal
        .upgrades
        .iter()
        .min_by_key(|(id, _)| **id)
        .unwrap();
    let (chance, bonus) = (holder.chance, holder.bonus_chance);
    ask(
        &mut world,
        cp::ex_opcodes::EX_UPGRADE_SYSTEM_PROB_LIST,
        &[2, id],
    );
    let p = find(&drain(&mut rx), 0x39B).unwrap();
    assert_eq!(
        (int_at(&p, 3), int_at(&p, 7), int_at(&p, 11), int_at(&p, 15)),
        (2, id, (chance * 10000.0) as i32, (bonus * 10000.0) as i32)
    );
    ask(
        &mut world,
        cp::ex_opcodes::EX_UPGRADE_SYSTEM_PROB_LIST,
        &[2, -5],
    );
    assert!(find(&drain(&mut rx), 0x39B).is_none());
}

/// The combination list finds the pair by both slots' ids and enchants.
#[test]
fn the_combination_list_finds_the_pair() {
    let (mut world, mut rx) = prob_world();
    world.data.combination_items =
        crate::data::combination_items_data::CombinationItemsData::load_from(
            crate::data::DIST_GAME,
            &world.data.item_data,
        );
    let pair = world.data.combination_items.items[0].clone();
    let one = inventory::add_inventory_item(&mut world, PLAYER, pair.item_one, 1).unwrap()[0];
    let two = inventory::add_inventory_item(&mut world, PLAYER, pair.item_two, 1).unwrap()[0];
    {
        let inv = world
            .objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap();
        inv.set_item_enchant(one, pair.enchant_one);
        inv.set_item_enchant(two, pair.enchant_two);
    }
    drain(&mut rx);
    ask(
        &mut world,
        cp::ex_opcodes::EX_COMBINATION_PROB_LIST,
        &[one, two],
    );
    let p = find(&drain(&mut rx), 0x39C).unwrap();
    assert_eq!(
        (int_at(&p, 3), int_at(&p, 7), int_at(&p, 11)),
        (one, two, (pair.chance * 10000.0) as i32)
    );
}
