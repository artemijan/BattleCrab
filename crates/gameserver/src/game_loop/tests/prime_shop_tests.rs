//! The prime shop requests (`clientpackets/primeshop`).

use super::*;
use crate::data::prime_shop_data::{PrimeShopGroup, PrimeShopItem};
use crate::model::components::commerce::PrimeShopRequest;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const BR_ID: i32 = 2090029;

fn shop_world(points: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .prime_points = points;
    world.data.prime_shop.items.push(PrimeShopGroup {
        br_id: BR_ID,
        price: 100,
        days_of_week: 127,
        max_stock: -1,
        items: vec![PrimeShopItem {
            id: crate::data::item_data::ADENA_ID,
            count: 10,
            weight: 0,
            tradable: 1,
        }],
        ..Default::default()
    });
    (world, rx)
}

fn ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect()
}

fn buy(world: &mut World, br_id: i32, count: i32) {
    let mut body = br_id.to_le_bytes().to_vec();
    body.extend(count.to_le_bytes());
    on_packet(world, 1, ex_packet(exop::EX_BR_BUY_PRODUCT_REQ, &body));
}

fn replies(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<i32> {
    drain(rx)
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_BR_BUY_PRODUCT_ACK))
        .map(|p| ints(p)[0])
        .collect()
}

fn adena(world: &World) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&100)
        .unwrap()
        .count_of(crate::data::item_data::ADENA_ID)
}

fn gift_body(br_id: i32, count: i32, name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(br_id);
    w.write_i32(count);
    for s in [name, "title", "body"] {
        w.write_string(s);
    }
    w.into_bytes()
}

/// **The game point request answers the account's points.**
#[test]
fn the_game_point_request_answers_the_points() {
    let (mut world, mut rx) = shop_world(500);
    on_packet(&mut world, 1, ex_packet(exop::EX_BR_GAME_POINT_REQ, &[]));
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_BR_NOTIFY_GAME_POINT).unwrap();
    assert_eq!(ints(&pkt), [100, 500, 0, 0]);
}

/// **The home page lists the products; history sends nothing.**
#[test]
fn the_home_page_lists_the_products() {
    let (mut world, mut rx) = shop_world(0);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BR_PRODUCT_LIST_REQ, &1i32.to_le_bytes()),
    );
    assert!(drain(&mut rx).is_empty());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BR_PRODUCT_LIST_REQ, &0i32.to_le_bytes()),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_BR_PRODUCT_LIST_ACK).unwrap();
    // adena (8), hero coins (8), type (1), then the count.
    assert_eq!(i32::from_le_bytes(pkt[20..24].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(pkt[24..28].try_into().unwrap()), BR_ID);
}

/// **A purchase pays in prime points and gives the items times the count;
/// the request stays a second.**
#[test]
fn a_purchase_pays_points_and_gives_the_items() {
    let (mut world, mut rx) = shop_world(500);
    drain(&mut rx);
    buy(&mut world, BR_ID, 2);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&100)
            .unwrap()
            .prime_points,
        300
    );
    assert_eq!(adena(&world), 20);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_SUCCESS]);
    buy(&mut world, BR_ID, 1);
    assert_eq!(
        replies(&mut rx),
        [server_packets::BR_REPLY_INVALID_USER_STATE]
    );
    advance_ticks(&mut world, 10);
    buy(&mut world, BR_ID, 1);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_SUCCESS]);
}

/// **Too few points is a lack of points, and the request goes at once.**
#[test]
fn too_few_points_frees_the_request_at_once() {
    let (mut world, mut rx) = shop_world(50);
    drain(&mut rx);
    buy(&mut world, BR_ID, 1);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_LACK_OF_POINT]);
    assert!(!world.objects.has_component::<PrimeShopRequest>(&100));
    assert_eq!(adena(&world), 0);
}

/// **An unknown product is an invalid product.**
#[test]
fn an_unknown_product_is_invalid() {
    let (mut world, mut rx) = shop_world(500);
    drain(&mut rx);
    buy(&mut world, 1, 1);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_INVALID_PRODUCT]);
}

/// **A used-up daily limit is sold out, and the list shows the limit
/// twice.**
#[test]
fn a_daily_limit_sells_out() {
    let (mut world, mut rx) = shop_world(500);
    world.data.prime_shop.items[0].account_daily_limit = 1;
    buy(&mut world, BR_ID, 1);
    advance_ticks(&mut world, 10);
    drain(&mut rx);
    buy(&mut world, BR_ID, 1);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_SOLD_OUT]);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BR_PRODUCT_LIST_REQ, &0i32.to_le_bytes()),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_BR_PRODUCT_LIST_ACK).unwrap();
    // id 4, cat 1, payment 1, price 4, panel 1, recommended 4, sale 8,
    // days and hours 5: the stock pair starts 28 bytes in.
    let at = 24 + 28;
    assert_eq!(i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap()), 1);
    assert_eq!(
        i32::from_le_bytes(pkt[at + 4..at + 8].try_into().unwrap()),
        1
    );
    crate::game_loop::commerce::prime_shop::reset_daily(&mut world);
    advance_ticks(&mut world, 10);
    buy(&mut world, BR_ID, 1);
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_SUCCESS]);
}

/// **A gift mails the items to the receiver.**
#[test]
fn a_gift_mails_the_items() {
    let (mut world, mut rx) = shop_world(500);
    world.char_ids_by_name.insert("friend".to_string(), 200);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_BR_BUY_PRODUCT_GIFT_REQ,
            &gift_body(BR_ID, 3, "Friend"),
        ),
    );
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_SUCCESS]);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&100)
            .unwrap()
            .prime_points,
        200
    );
    let mail = world.mail.inbox(200);
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].subject, "title");
    let id = mail[0].id;
    assert_eq!(
        world.mail.attachments[&id].count_of(crate::data::item_data::ADENA_ID),
        30
    );
}

/// **A gift to an unknown name is an invalid user; a gift of an unknown
/// product to a known one throws and keeps the request for good.**
#[test]
fn a_gift_of_an_unknown_product_keeps_the_request() {
    let (mut world, mut rx) = shop_world(500);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            exop::EX_BR_BUY_PRODUCT_GIFT_REQ,
            &gift_body(BR_ID, 1, "Nobody"),
        ),
    );
    assert_eq!(replies(&mut rx), [server_packets::BR_REPLY_INVALID_USER]);
    world.char_ids_by_name.insert("friend".to_string(), 200);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_BR_BUY_PRODUCT_GIFT_REQ, &gift_body(1, 1, "Friend")),
    );
    assert!(replies(&mut rx).is_empty());
    advance_ticks(&mut world, 100);
    buy(&mut world, BR_ID, 1);
    assert_eq!(
        replies(&mut rx),
        [server_packets::BR_REPLY_INVALID_USER_STATE]
    );
}
