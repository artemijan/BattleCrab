//! `EnchantItemOptionsData`: the options a worn item gives at its enchant
//! level (`Item.applyEnchantStats` / `clearEnchantStats`).

use super::*;
use crate::data::option_data::OptionEntry;
use crate::model::skill::effects::StatModifierEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 9920;
/// Bastard Sword: enchanting it moves P.Atk, never P.Def.
const SWORD: i32 = 69;

fn p_def_option(id: i32, amount: f64) -> OptionEntry {
    OptionEntry {
        id,
        effects: vec![StatModifierEffect {
            stat: Stat::PhysicalDefence,
            mode: StatModifierType::Diff,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
            gate: None,
        }],
        ..Default::default()
    }
}

/// Worn at +0 the +0 option applies; enchanted to +1 it swaps for the +1
/// option; taken off, neither stays. An unworn item gives nothing.
#[test]
fn the_options_follow_the_worn_items_enchant_level() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4700_0300..0x4700_0400;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    world
        .data
        .options
        .insert_for_test(p_def_option(4101, 200.0));
    world.data.options.insert_for_test(p_def_option(4102, 50.0));
    world
        .data
        .enchant_item_options
        .insert_for_test(SWORD, 0, [4101, 0, 0]);
    world
        .data
        .enchant_item_options
        .insert_for_test(SWORD, 1, [4102, 0, 0]);
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    drain(&mut rx);
    let base = pcs(&world, PLAYER).p_def;

    // Not worn: an enchant change applies nothing.
    crate::game_loop::items::agathion::set_item_enchant(&mut world, PLAYER, sword, 1);
    assert_eq!(pcs(&world, PLAYER).p_def, base);
    crate::game_loop::items::agathion::set_item_enchant(&mut world, PLAYER, sword, 0);

    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    assert_eq!(pcs(&world, PLAYER).p_def, base + 200.0);

    crate::game_loop::items::agathion::set_item_enchant(&mut world, PLAYER, sword, 1);
    assert_eq!(pcs(&world, PLAYER).p_def, base + 50.0);

    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    assert_eq!(pcs(&world, PLAYER).p_def, base);
}

/// The dist table: the Fire Dragon Pendant gives option 60000 + its level.
#[test]
fn loads_the_dist_table() {
    let items = dist::items_owned();
    let options = crate::data::option_data::OptionData::load_from(crate::data::DIST_GAME);
    let data = crate::data::enchant_item_options_data::EnchantItemOptionsData::load_from(
        crate::data::DIST_GAME,
        &items,
        &options,
    );
    assert!(data.has_options(29704));
    assert_eq!(data.options(29704, 1), Some([60001, 0, 0]));
    assert_eq!(data.options(29704, 99), None);
}
