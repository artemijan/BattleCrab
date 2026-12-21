//! Private store setup as Java has it: the `PrivateStore` user action, the
//! two manage packets, `SetPrivateStoreListSell` / `Buy` and the quits.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::private_store;
use crate::model::components::commerce::{PrivateBuyStore, PrivateStore};
use crate::network::client_packets::opcodes as cop;
use crate::network::server_packets::sm_ids;

const OWNER: i32 = 9900;

fn shopkeeper() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, OWNER, 0);
    inventory::add_inventory_item(&mut world, OWNER, 1458, 10).unwrap(); // Crystal D
    inventory::add_inventory_item(&mut world, OWNER, 57, 1000).unwrap();
    drain(&mut rx);
    (world, rx)
}

fn sell_list(lines: &[(i32, i64, i64)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_SELL);
    w.write_i32(0); // not a package
    w.write_i32(lines.len() as i32);
    for &(oid, count, price) in lines {
        w.write_i32(oid);
        w.write_i64(count);
        w.write_i64(price);
    }
    w.into_bytes()
}

fn store_type(world: &World) -> u8 {
    world
        .objects
        .get_component::<Player>(&OWNER)
        .unwrap()
        .store_type
}

fn sell_items(world: &World) -> usize {
    world
        .objects
        .get_component::<PrivateStore>(&OWNER)
        .map_or(0, |s| s.items.len())
}

#[test]
fn the_store_action_opens_the_manage_window_in_sell_manage() {
    let (mut world, mut rx) = shopkeeper();
    private_store::handle_store_action(&mut world, 1, 1);
    assert_eq!(store_type(&world), 2, "SELL_MANAGE");
    assert_eq!(
        drain(&mut rx)
            .iter()
            .filter(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_MANAGE_LIST)
            .count(),
        2,
        "both phases of the manage window"
    );
}

#[test]
fn the_manage_sell_packet_opens_nothing() {
    let (mut world, mut rx) = shopkeeper();
    on_packet(&mut world, 1, vec![cop::REQUEST_PRIVATE_STORE_MANAGE_SELL]);
    assert_eq!(store_type(&world), 0);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn a_sell_store_sits_its_owner() {
    let (mut world, _rx) = shopkeeper();
    let crystal = item_oid(&world, OWNER, 1458);
    on_packet(&mut world, 1, sell_list(&[(crystal, 4, 100)]));
    assert_eq!(store_type(&world), 1);
    assert_eq!(sell_items(&world), 1);
    assert!(crate::game_loop::character::sit_stand::is_sitting(
        &world, OWNER
    ));
}

#[test]
fn a_malformed_sell_list_resets_the_store_type() {
    let (mut world, mut rx) = shopkeeper();
    private_store::handle_store_action(&mut world, 1, 1);
    drain(&mut rx);
    let mut body = sell_list(&[(item_oid(&world, OWNER, 1458), 4, 100)]);
    body.push(0); // a byte past the lines
    on_packet(&mut world, 1, body);
    assert!(has_sm(&drain(&mut rx), sm_ids::INCORRECT_ITEM_COUNT));
    assert_eq!(store_type(&world), 0);
}

#[test]
fn an_over_count_line_is_skipped_and_the_store_still_opens() {
    let (mut world, _rx) = shopkeeper();
    let crystal = item_oid(&world, OWNER, 1458);
    on_packet(&mut world, 1, sell_list(&[(crystal, 11, 100)]));
    assert_eq!(store_type(&world), 1, "Java opens the store with no lines");
    assert_eq!(sell_items(&world), 0);
}

#[test]
fn an_over_priced_sell_line_is_an_out_of_pocket_message() {
    let (mut world, mut rx) = shopkeeper();
    let crystal = item_oid(&world, OWNER, 1458);
    let price = world.cfg.character.max_adena / 2 + 1;
    on_packet(&mut world, 1, sell_list(&[(crystal, 2, price)]));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT
    ));
    assert_eq!(store_type(&world), 0);
    assert!(
        world.objects.has_component::<Player>(&OWNER),
        "no punishment"
    );
}

#[test]
fn quitting_keeps_the_list_until_the_action_clears_it() {
    let (mut world, _rx) = shopkeeper();
    let crystal = item_oid(&world, OWNER, 1458);
    on_packet(&mut world, 1, sell_list(&[(crystal, 4, 100)]));

    on_packet(&mut world, 1, vec![cop::REQUEST_PRIVATE_STORE_QUIT_SELL]);
    assert_eq!(store_type(&world), 0);
    assert_eq!(sell_items(&world), 1, "the sell list outlives the store");

    // From NONE the action opens the window over the old list…
    private_store::handle_store_action(&mut world, 1, 1);
    assert_eq!((store_type(&world), sell_items(&world)), (2, 1));
    // …and from SELL_MANAGE it clears the list and reopens.
    private_store::handle_store_action(&mut world, 1, 1);
    assert_eq!((store_type(&world), sell_items(&world)), (2, 0));
}

#[test]
fn a_store_in_combat_is_refused_with_the_window_again() {
    let (mut world, mut rx) = shopkeeper();
    crate::game_loop::combat::refresh_attack_stance(&mut world, OWNER);
    let crystal = item_oid(&world, OWNER, 1458);
    on_packet(&mut world, 1, sell_list(&[(crystal, 4, 100)]));
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::WHILE_YOU_ARE_ENGAGED_IN_COMBAT_YOU_CANNOT_OPERATE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    ));
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::PRIVATE_STORE_MANAGE_LIST)
    );
    assert_eq!(store_type(&world), 0);
}

#[test]
fn the_manage_buy_packet_flags_buy_manage() {
    let (mut world, _rx) = shopkeeper();
    on_packet(&mut world, 1, vec![cop::REQUEST_PRIVATE_STORE_MANAGE_BUY]);
    assert_eq!(store_type(&world), 4, "BUY_MANAGE");
}

#[test]
fn a_slot_overflow_clears_the_wanted_list() {
    let (mut world, mut rx) = shopkeeper();
    world.objects.add_components(
        &OWNER,
        PrivateBuyStore {
            items: vec![crate::model::components::commerce::WantedItem {
                item_id: 1459,
                count: 1,
                price: 1,
                enchant: 0,
            }],
            title: "old".into(),
            locked: false,
        },
    );
    let lines: Vec<(i32, i64, i64)> = (0..20).map(|_| (1458, 1, 1)).collect();
    let mut w = PacketWriter::new();
    w.write_u8(cop::SET_PRIVATE_STORE_LIST_BUY);
    w.write_i32(lines.len() as i32);
    for &(item_id, count, price) in &lines {
        w.write_i32(item_id);
        w.write_i16(0);
        w.write_i16(0);
        w.write_i64(count);
        w.write_i64(price);
        w.write_i32(0);
        w.write_i32(0);
        for _ in 0..8 {
            w.write_i16(0);
        }
        w.write_i32(0);
        w.write_u8(0);
        w.write_u8(0);
    }
    on_packet(&mut world, 1, w.into_bytes());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED
    ));
    let store = world
        .objects
        .get_component::<PrivateBuyStore>(&OWNER)
        .unwrap();
    assert!(
        store.items.is_empty(),
        "Java clears the list before the slot check"
    );
    assert_eq!(store.title, "old");
}
