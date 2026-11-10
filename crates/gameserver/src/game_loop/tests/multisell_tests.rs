//! Java `MultiSellChoose` parity on the Essence dist: chance lists, enchanted
//! ingredients, special-currency products and ingredients.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::data::multisell_data::{Ingredient, MultisellEntry, MultisellList, Product};
use crate::game_loop::commerce::limit_shop::instances_of;
use crate::game_loop::commerce::multisell::{handle_multi_sell_choose, separate_and_send};
use crate::model::components::player::LastFolkNpc;

const DIST: &str = crate::data::DIST_GAME;
const PLAYER: i32 = 7301;
const NPC_OID: i32 = 0x7300_2000;

/// A player beside `npc_id` (its last folk npc) with `list_id` open.
fn at_trader(npc_id: i32, list_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    world.id_pool = 0x7300_0000..0x7300_1000;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, npc_id, "Merchant", 70, 0, 0, 0);
    world.objects.add_components(&PLAYER, LastFolkNpc(NPC_OID));
    separate_and_send(&mut world, 1, PLAYER, Some(NPC_OID), list_id, false);
    (world, rx)
}

/// Stone's 3411907 is a chance list: one roll walks the products in order,
/// skipping a `chance="0"` row, and only the product it lands on is given.
#[test]
fn a_chance_list_gives_the_one_product_the_roll_lands_on() {
    const SCROLL: i32 = 91959;
    const STONE: i32 = 92428;
    let (mut world, mut rx) = at_trader(34119, 3411907);
    inventory::add_inventory_item(&mut world, PLAYER, SCROLL, 200);
    drain(&mut rx);

    // 3.0: past the 0% row, inside the 5% one.
    world.force_roll(30_000);
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(3411907, 1, 1));
    assert_eq!(item_count(&world, PLAYER, STONE), 1, "the 5% stone");
    assert_eq!(
        item_count(&world, PLAYER, SCROLL),
        100,
        "100 scrolls paid, none back"
    );

    // 60.0: past 0 and 5, inside the 95% row — 20 scrolls back.
    separate_and_send(&mut world, 1, PLAYER, Some(NPC_OID), 3411907, false);
    world.force_roll(600_000);
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(3411907, 1, 1));
    assert_eq!(item_count(&world, PLAYER, STONE), 1, "no second stone");
    assert_eq!(item_count(&world, PLAYER, SCROLL), 20);
}

/// Pona's 3093604 trades a +1 Black Sayha's Cloak for a +1 Cloak of
/// Protection: the ingredient must be exactly +1, and the product's
/// `enchantmentLevel` (under the cloak groups' cap) is applied.
#[test]
fn an_enchanted_ingredient_must_match_its_level_and_the_product_keeps_its_own() {
    const SAYHA: i32 = 91210;
    const PROTECTION: i32 = 93301;
    let (mut world, mut rx) = at_trader(30936, 3093604);
    let oid = inventory::add_inventory_item(&mut world, PLAYER, SAYHA, 1).unwrap()[0];
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_enchant_level(oid, 2);
    drain(&mut rx);

    // +2 is not +1: refused with REQUIRED_S1, the cloak kept.
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(3093604, 1, 1));
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::REQUIRED_S1
    ));
    assert_eq!(item_count(&world, PLAYER, SAYHA), 1);
    assert_eq!(item_count(&world, PLAYER, PROTECTION), 0);

    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .set_enchant_level(oid, 1);
    separate_and_send(&mut world, 1, PLAYER, Some(NPC_OID), 3093604, false);
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(3093604, 1, 1));
    assert_eq!(
        item_count(&world, PLAYER, SAYHA),
        0,
        "the +1 cloak is taken"
    );
    assert_eq!(
        instances_of(&world, PLAYER, PROTECTION, 1).len(),
        1,
        "a +1 Cloak of Protection is given"
    );
}

/// 600024's second row sells 1000 clan reputation for adena: a clanless
/// buyer is refused before anything is taken; a clan member's clan gains it.
#[test]
fn a_clan_reputation_product_needs_a_clan_and_credits_it() {
    const CLAN: i32 = 7302;
    let (mut world, mut rx) = at_trader(30001, 600024);
    inventory::add_inventory_item(&mut world, PLAYER, ADENA_ID, 1_000_000);
    drain(&mut rx);

    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(600024, 2, 1));
    let out = drain(&mut rx);
    assert!(has_system_message(
        &out,
        server_packets::sm_ids::YOU_ARE_NOT_A_CLAN_MEMBER_2
    ));
    assert_eq!(
        item_count(&world, PLAYER, ADENA_ID),
        1_000_000,
        "nothing taken"
    );

    world.clans.insert(CLAN, test_clan(CLAN, PLAYER));
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .clan_id = CLAN;
    separate_and_send(&mut world, 1, PLAYER, Some(NPC_OID), 600024, false);
    handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(600024, 2, 1));
    assert_eq!(item_count(&world, PLAYER, ADENA_ID), 0);
    assert_eq!(world.clans.get(&CLAN).unwrap().reputation_score, 1000);
}

/// A list paying with fame (`-300`) or raid points (`-500`): the Essence dist
/// has none, so these are synthetic. Short refuses with the currency's own
/// line; enough spends it.
#[test]
fn fame_and_raid_point_ingredients_refuse_short_and_spend_otherwise() {
    const LIST: i32 = 990_601;
    let (mut world, ..) = test_world();
    load_real_multisell_data(&mut world, DIST);
    world.id_pool = 0x7300_0000..0x7300_1000;
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let list = |id: i32| MultisellList {
        list_id: LIST,
        is_chance_multisell: false,
        apply_taxes: false,
        maintain_enchantment: false,
        ingredient_multiplier: 1.0,
        product_multiplier: 1.0,
        entries: vec![MultisellEntry {
            ingredients: vec![Ingredient {
                id,
                count: 100,
                enchant_level: 0,
                maintain: false,
            }],
            products: vec![Product {
                id: ADENA_ID,
                count: 1,
                chance: None,
                enchant_level: 0,
            }],
            stackable: true,
        }],
        npcs_allowed: Some([-1].into()),
    };
    let buy = |world: &mut World| {
        separate_and_send(world, 1, PLAYER, None, LIST, false);
        handle_multi_sell_choose(world, 1, &multisell_choose_body(LIST, 1, 1));
    };

    for (id, short) in [
        (
            -300,
            server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REPUTATION_POINTS,
        ),
        (-500, server_packets::sm_ids::NOT_ENOUGH_RAID_POINTS),
    ] {
        world.data.multisells.insert_for_test(list(id));
        let set = |world: &mut World, v: i32| {
            let p = world.objects.get_component_mut::<Player>(&PLAYER).unwrap();
            if id == -300 {
                p.fame = v;
            } else {
                p.raidboss_points = v;
            }
        };
        let get = |world: &World| {
            let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
            if id == -300 {
                p.fame
            } else {
                p.raidboss_points
            }
        };
        let adena = item_count(&world, PLAYER, ADENA_ID);

        set(&mut world, 99);
        drain(&mut rx);
        buy(&mut world);
        assert!(has_system_message(&drain(&mut rx), short), "{id} short");
        assert_eq!(get(&world), 99);
        assert_eq!(item_count(&world, PLAYER, ADENA_ID), adena);

        set(&mut world, 150);
        buy(&mut world);
        assert_eq!(get(&world), 50, "{id} spent");
        assert_eq!(item_count(&world, PLAYER, ADENA_ID), adena + 1);
    }
}
