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
