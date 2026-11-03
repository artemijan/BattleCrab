//! The L-Coin store and the clan shop: the lists, a purchase, the account
//! limits and their reset.

use super::*;
use crate::game_loop::commerce::limit_shop;
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
const L_COIN: i32 = 91663;

fn shop_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    set_level(&mut world, PLAYER, 40);
    (world, rx)
}

fn buy_body(shop: u8, product: i32, amount: i32) -> Vec<u8> {
    let mut body = vec![shop];
    body.extend(product.to_le_bytes());
    body.extend(amount.to_le_bytes());
    body
}

/// Buy, then read the result: success and the remaining count.
fn buy(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    shop: u8,
    product: i32,
    amount: i32,
) -> (bool, i32) {
    drain(rx);
    limit_shop::handle_buy(world, 1, &buy_body(shop, product, amount));
    let pkt = find_ex_opcode(rx, opcodes::EX_PURCHASE_LIMIT_SHOP_ITEM_BUY).expect("result");
    let success = pkt[3] == 0;
    let remaining = i32::from_le_bytes(pkt[pkt.len() - 4..].try_into().unwrap());
    (success, remaining)
}

/// Let the one-second purchase lock lapse.
fn unlock(world: &mut World) {
    world.tick += 10;
}

fn count(world: &World, item_id: i32) -> i64 {
    crate::game_loop::character::inventory::count_of(world, PLAYER, item_id)
}

#[test]
fn the_store_lists_its_products_with_what_the_account_has_left() {
    let (mut world, mut rx) = shop_world();
    crate::game_loop::helpers::set_account_var_int(&mut world, PLAYER, "LCSDailyCount94690", 2);
    drain(&mut rx);
    limit_shop::handle_list(&mut world, 1, &[3]);
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_PURCHASE_LIMIT_SHOP_ITEM_LIST_NEW).expect("list");
    assert_eq!(&pkt[3..6], &[3, 1, 1], "shop 3, page 1 of 1");
    assert_eq!(i32::from_le_bytes(pkt[6..10].try_into().unwrap()), 62);
    // Each row: 2 ids, 5 ingredients, 5 counts, 5 enchants, remaining,
    // 2 zeros, a short, 5 chances.
    let row = 8 + 20 + 40 + 10 + 4 + 8 + 2 + 20;
    let rows: Vec<&[u8]> = pkt[10..].chunks(row).collect();
    let remaining_of = |product: i32| {
        let r = rows
            .iter()
            .find(|r| i32::from_le_bytes(r[0..4].try_into().unwrap()) == product)
            .unwrap();
        i32::from_le_bytes(r[78..82].try_into().unwrap())
    };
    assert_eq!(remaining_of(13), 1, "no limit");
    assert_eq!(remaining_of(133), 3, "5 a day, 2 bought");
    let first_chance = i32::from_le_bytes(rows[0][92..96].try_into().unwrap());
    assert_eq!(first_chance, 10_000_000);

    drain(&mut rx);
    limit_shop::handle_list(&mut world, 1, &[4]);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_PURCHASE_LIMIT_CRAFT_ITEM_LIST).is_some());
}

#[test]
fn a_purchase_takes_the_ingredients_and_gives_the_production() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, L_COIN, 50);
    assert_eq!(buy(&mut world, &mut rx, 3, 13, 2), (true, 0));
    assert_eq!(count(&world, L_COIN), 10);
    assert_eq!(count(&world, 91689), 2);

    // Within the second, a purchase is still under way.
    drain(&mut rx);
    limit_shop::handle_buy(&mut world, 1, &buy_body(3, 13, 1));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_BR_BUY_PRODUCT_ACK).is_some());
    assert_eq!(count(&world, L_COIN), 10);

    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 13, 1), (false, 0), "10 of 20");
    assert_eq!(count(&world, 91689), 2);
}

#[test]
fn the_daily_limit_holds_until_the_reset() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 10_000_000);
    assert_eq!(buy(&mut world, &mut rx, 3, 133, 4), (true, 1));
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 133, 2), (false, 0), "5 a day");
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 133, 1), (true, 4));
    assert_eq!(
        crate::game_loop::helpers::account_var_int(&world, PLAYER, "LCSDailyCount94690", 0),
        5
    );
    assert_eq!(count(&world, 57), 5_000_000);

    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false, false);
    assert_eq!(
        crate::game_loop::helpers::account_var_int(&world, PLAYER, "LCSDailyCount94690", -1),
        -1
    );
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 133, 1), (true, 4));
}

#[test]
fn the_weekly_limit_waits_for_wednesday() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 50_000_000);
    // Weekly limits are left out of the remaining count.
    assert_eq!(buy(&mut world, &mut rx, 3, 852, 1), (true, 0));
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 852, 1), (false, 0));
    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, false, false);
    unlock(&mut world);
    assert_eq!(
        buy(&mut world, &mut rx, 3, 852, 1),
        (false, 0),
        "not a Wednesday"
    );
    crate::game_loop::upkeep::daily_tasks::run_reset(&mut world, true, false);
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 3, 852, 1), (true, 0));
}

#[test]
fn the_clan_shop_takes_honor_coins() {
    let (mut world, mut rx) = shop_world();
    crate::game_loop::helpers::set_player_var(
        &mut world,
        PLAYER,
        crate::model::components::player::HONOR_COINS,
        "10",
    );
    assert_eq!(buy(&mut world, &mut rx, 100, 300, 1), (true, 14));
    assert_eq!(
        crate::game_loop::clans::pledge_donation::honor_coins(&world, PLAYER),
        2
    );
    assert_eq!(count(&world, 91641), 1);
    unlock(&mut world);
    assert_eq!(buy(&mut world, &mut rx, 100, 300, 1), (false, 15), "2 of 8");
}

fn craft_body(
    product: i32,
    amount: i32,
    succession: i32,
    material: i32,
    costs: [i32; 5],
) -> Vec<u8> {
    [product, amount, succession, material]
        .into_iter()
        .chain(costs)
        .flat_map(i32::to_le_bytes)
        .collect()
}

/// Craft, then read the result: success, the reward count and the
/// remaining count.
fn craft(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    body: &[u8],
) -> (bool, i32, i32) {
    drain(rx);
    limit_shop::handle_craft(world, 1, body);
    let pkt = find_ex_opcode(rx, opcodes::EX_PURCHASE_LIMIT_SHOP_ITEM_BUY).expect("result");
    let rewards = i32::from_le_bytes(pkt[9..13].try_into().unwrap());
    let remaining = i32::from_le_bytes(pkt[pkt.len() - 4..].try_into().unwrap());
    (pkt[3] == 0, rewards, remaining)
}

const DRAGON_SWORDS: [i32; 4] = [103875, 103833, 103847, 103861];

#[test]
fn a_named_choice_pays_the_slot_and_each_unit_rolls_a_production() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_200_000_000);
    give_item(&mut world, PLAYER, 0x7300_0002, 98136, 3);
    give_item(&mut world, PLAYER, 0x7300_0003, 103875, 1);
    let body = craft_body(6736, 1, 0, 0, [0x7300_0003, 0, 0, 0, 0]);
    assert_eq!(craft(&mut world, &mut rx, &body), (true, 1, 0));
    // Four alternatives and the essence fill the five ingredients; the adena
    // after them was never loaded.
    assert_eq!(count(&world, 57), 1_200_000_000);
    assert_eq!(count(&world, 98136), 0);
    let swords: i64 = DRAGON_SWORDS.iter().map(|&id| count(&world, id)).sum();
    assert_eq!(swords, 1, "the named sword went, one came");
}

#[test]
fn an_unnamed_choice_wants_every_alternative() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_200_000_000);
    give_item(&mut world, PLAYER, 0x7300_0002, 98136, 3);
    give_item(&mut world, PLAYER, 0x7300_0003, 103875, 1);
    let body = craft_body(6736, 1, 0, 0, [0; 5]);
    assert_eq!(craft(&mut world, &mut rx, &body), (false, 0, 0));
    assert_eq!(count(&world, 103875), 1);
}

#[test]
fn the_keep_option_carries_the_enchant_and_augmentation_for_a_fee() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 10_000_000);
    give_item(&mut world, PLAYER, 0x7300_0002, 97259, 1);
    give_item(&mut world, PLAYER, 0x7300_0003, 97259, 1);
    {
        let inv = world
            .objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap();
        inv.set_enchant_level(0x7300_0002, 4);
        inv.set_enchant_level(0x7300_0003, 4);
        inv.set_augmentation(0x7300_0002, 8723, [4001, 4002, 0]);
    }
    let body = craft_body(5690, 1, 0x7300_0002, 0x7300_0003, [0; 5]);
    assert_eq!(craft(&mut world, &mut rx, &body), (true, 1, 0));
    assert_eq!(count(&world, 97259), 0);
    assert_eq!(count(&world, 57), 5_000_000, "the transfer fee");
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    let made = inv
        .items()
        .iter()
        .find(|i| i.item_id == 102672)
        .expect("product");
    assert_eq!(made.enchant_level, 4);
    assert_eq!(
        (made.augment_mineral, made.augment_options()),
        (8723, [4001, 4002, 0])
    );
}

#[test]
fn a_craft_limit_is_checked_by_product_but_counted_by_production() {
    let (mut world, mut rx) = shop_world();
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000_000);
    give_item(&mut world, PLAYER, 0x7300_0002, 104143, 6000);
    let body = craft_body(6890, 1, 0, 0, [0; 5]);
    assert_eq!(craft(&mut world, &mut rx, &body), (true, 1, 1));
    unlock(&mut world);
    assert_eq!(
        craft(&mut world, &mut rx, &body),
        (true, 1, 1),
        "one a day, twice"
    );
    assert_eq!(
        crate::game_loop::helpers::account_var_int(&world, PLAYER, "LCSDailyCount103940", 0),
        2
    );
    assert_eq!(count(&world, 103940), 2);
}
