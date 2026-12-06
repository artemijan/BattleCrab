//! The Salvation clan shop (pledge V2 ex 0x149 / 0x14F).

use super::*;
use crate::data::clan_shop_data::ClanShopProduct;
use crate::network::client_packets::ex_opcodes as exop;

const CLAN: i32 = 5000;
const BUYER: i32 = 3001;
const SCROLL: i32 = 48282;
const DETECTOR: i32 = 48283;

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_rx, _link_rx) = quest_test_world();
    let rx = ingame_player(&mut world, 1, BUYER, 0, 0, 0);
    install_clan(&mut world, CLAN, &[BUYER]);
    world.clans.get_mut(&CLAN).unwrap().level = 5;
    add_quest_items(
        &mut world,
        &[
            (57, "Adena", false),
            (SCROLL, "Party Scroll of Escape", false),
            (DETECTOR, "Stealth Detector", false),
        ],
    );
    let shop = &mut world.data.clan_shop;
    shop.insert_for_test(ClanShopProduct {
        clan_level: 1,
        item_id: SCROLL,
        count: 1,
        adena: 0,
        fame: 2000,
    });
    shop.insert_for_test(ClanShopProduct {
        clan_level: 10,
        item_id: DETECTOR,
        count: 1,
        adena: 500_000,
        fame: 2000,
    });
    (world, rx)
}

fn buy(world: &mut World, item_id: i32, count: i32) {
    let body = [item_id.to_le_bytes(), count.to_le_bytes()].concat();
    on_packet(world, 1, ex_packet(exop::EX_PLEDGE_ITEM_BUY, &body));
}

fn buy_result(pkts: &[Vec<u8>]) -> Option<i32> {
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_ITEM_BUY))?;
    Some(i32::from_le_bytes(p[3..7].try_into().unwrap()))
}

/// The list: a count, then per product the item block and the state byte
/// (2 available at level 5, 0 locked for the level-10 product).
#[test]
fn item_list_marks_locked_products() {
    let (mut world, mut rx) = setup();
    on_packet(&mut world, 1, ex_packet(exop::EX_PLEDGE_ITEM_LIST, &[]));
    let pkts = drain(&mut rx);
    let p = pkts
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_PLEDGE_ITEM_LIST))
        .expect("ExPledgeItemList");
    assert_eq!(i16::from_le_bytes([p[3], p[4]]), 2);
    // Each entry: a 43-byte item block (no masked blocks), then state (1),
    // adena (8), fame (4), level (1), mastery (1), 8+4+4+4+2+2.
    let entry = 43 + 1 + 8 + 4 + 1 + 1 + 8 + 4 + 4 + 4 + 2 + 2;
    assert_eq!(p.len(), 5 + 2 * entry);
    let first = &p[5..5 + entry];
    assert_eq!(i32::from_le_bytes(first[5..9].try_into().unwrap()), SCROLL);
    assert_eq!(first[43], 2);
    assert_eq!(i32::from_le_bytes(first[52..56].try_into().unwrap()), 2000);
    let second = &p[5 + entry..];
    assert_eq!(second[43], 0);
    assert_eq!(second[56], 10);
}

/// A fame purchase: fame taken, the item given with "You have obtained",
/// result 0.
#[test]
fn buying_spends_fame_and_gives_the_item() {
    let (mut world, mut rx) = setup();
    world
        .objects
        .get_component_mut::<Player>(&BUYER)
        .unwrap()
        .fame = 5000;
    buy(&mut world, SCROLL, 2);
    let pkts = drain(&mut rx);
    assert_eq!(buy_result(&pkts), Some(0));
    assert_eq!(count_of_item(&world, BUYER, SCROLL), 2);
    assert_eq!(
        world.objects.get_component::<Player>(&BUYER).unwrap().fame,
        1000
    );
    assert!(has_system_message(
        &pkts,
        server_packets::sm_ids::YOU_HAVE_OBTAINED_S2_S1
    ));
}

/// The result codes: bad count or product 1, locked 2, short of fame or
/// adena 3; a clanless buyer gets 1.
#[test]
fn buy_refusals() {
    let (mut world, mut rx) = setup();
    buy(&mut world, SCROLL, 0);
    assert_eq!(buy_result(&drain(&mut rx)), Some(1));
    buy(&mut world, SCROLL, 10_001);
    assert_eq!(buy_result(&drain(&mut rx)), Some(1));
    buy(&mut world, 12345, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(1));
    buy(&mut world, DETECTOR, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(2));
    buy(&mut world, SCROLL, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(3));

    world.clans.get_mut(&CLAN).unwrap().level = 10;
    world
        .objects
        .get_component_mut::<Player>(&BUYER)
        .unwrap()
        .fame = 2000;
    buy(&mut world, DETECTOR, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(3), "no adena");
    give_item(&mut world, BUYER, 0x4000_0001, 57, 600_000);
    buy(&mut world, DETECTOR, 1);
    let pkts = drain(&mut rx);
    assert_eq!(buy_result(&pkts), Some(0));
    assert_eq!(adena_of(&world, BUYER), 100_000);
    assert!(has_system_message(
        &pkts,
        server_packets::sm_ids::S1_ADENA_DISAPPEARED
    ));

    world
        .objects
        .get_component_mut::<Player>(&BUYER)
        .unwrap()
        .clan_id = 0;
    buy(&mut world, SCROLL, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(1));
}

/// F6: the slot check counts what is bought. A free non-stackable product
/// bought 10000 times needs 10000 slots and is refused; one fits.
#[test]
fn buy_checks_slots_for_the_items_bought() {
    let (mut world, mut rx) = setup();
    const FREE: i32 = 48284;
    world
        .data
        .item_data
        .insert_for_test(crate::data::item_data::template::ItemTemplate {
            item_id: FREE,
            name: "Free Token".into(),
            is_stackable: false,
            ..crate::data::item_data::template::ItemTemplate::for_test()
        });
    world.data.clan_shop.insert_for_test(ClanShopProduct {
        clan_level: 1,
        item_id: FREE,
        count: 1,
        adena: 0,
        fame: 0,
    });
    buy(&mut world, FREE, 10_000);
    assert_eq!(buy_result(&drain(&mut rx)), Some(3));
    assert_eq!(count_of_item(&world, BUYER, FREE), 0);
    buy(&mut world, FREE, 1);
    assert_eq!(buy_result(&drain(&mut rx)), Some(0));
    assert_eq!(count_of_item(&world, BUYER, FREE), 1);
}
