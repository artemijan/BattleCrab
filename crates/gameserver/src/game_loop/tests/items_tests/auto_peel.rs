//! The auto peel window (`ExRequestReadyItemAutoPeel` through
//! `ExRequestStopItemAutoPeel`) and the `ExtractableItems` answer to it.

use super::*;
use crate::data::item_data::template::CapsuledItem;
use crate::model::components::commerce::AutoPeelRequest;

const PLAYER: i32 = 9851;
const BOX: i32 = 49788; // Greater A-grade Enchant Scroll Pack
const POTION: i32 = 1060;
const SWORD: i32 = 69;

fn peel_world(
    boxes: i64,
    products: Vec<CapsuledItem>,
) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4300_0000..0x4300_0200;
    let mut t = world.data.item_data.get(BOX).unwrap().clone();
    t.handler = crate::data::item_data::kinds::ItemHandler::ExtractableItems;
    t.pre_conditions = Vec::new();
    t.is_stackable = true;
    t.capsuled_items = products;
    world.data.item_data.insert_for_test(t);
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    let oid = inventory::add_inventory_item(&mut world, PLAYER, BOX, boxes).unwrap()[0];
    drain(&mut rx);
    (world, rx, oid)
}

fn potions() -> Vec<CapsuledItem> {
    vec![CapsuledItem {
        item_id: POTION,
        min: 3,
        max: 3,
        chance: 100_000,
        ..Default::default()
    }]
}

fn ready(world: &mut World, oid: i32) {
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_READY_ITEM_AUTO_PEEL, &oid.to_le_bytes()),
    );
}

fn peel(world: &mut World, oid: i32, total: i64, remaining: i64) {
    let mut body = oid.to_le_bytes().to_vec();
    body.extend(total.to_le_bytes());
    body.extend(remaining.to_le_bytes());
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_REQUEST_ITEM_AUTO_PEEL, &body),
    );
}

/// `ExResultItemAutoPeel` as (result, total, remaining, [(id, count)]).
fn result_of(out: &[Vec<u8>]) -> Option<(u8, i64, i64, Vec<(i32, i64)>)> {
    let p = out.iter().find(|p| is_ex(p, 0x306))?;
    let long = |at: usize| i64::from_le_bytes(p[at..at + 8].try_into().unwrap());
    let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    let n = int(20) as usize;
    let items = (0..n)
        .map(|i| {
            let at = 24 + i * 18;
            (int(at), long(at + 4))
        })
        .collect();
    Some((p[3], long(4), long(12), items))
}

fn ready_answer(out: &[Vec<u8>]) -> Option<(u8, i32)> {
    out.iter()
        .find(|p| is_ex(p, 0x305))
        .map(|p| (p[3], i32::from_le_bytes(p[4..8].try_into().unwrap())))
}

/// Ready answers 1 for a box and opens the request; 0 for anything else.
#[test]
fn ready_takes_only_an_extractable_item() {
    let (mut world, mut rx, oid) = peel_world(2, potions());
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    drain(&mut rx);
    ready(&mut world, sword);
    assert_eq!(ready_answer(&drain(&mut rx)), Some((0, sword)));
    assert!(!world.objects.has_component::<AutoPeelRequest>(&PLAYER));
    ready(&mut world, oid);
    assert_eq!(ready_answer(&drain(&mut rx)), Some((1, oid)));
    assert!(world.objects.has_component::<AutoPeelRequest>(&PLAYER));
}

/// A peel opens one box and answers with the products and one peel less.
#[test]
fn a_peel_opens_one_box_and_answers() {
    let (mut world, mut rx, oid) = peel_world(2, potions());
    ready(&mut world, oid);
    drain(&mut rx);
    peel(&mut world, oid, 2, 2);
    assert_eq!(item_count(&world, PLAYER, BOX), 1);
    assert_eq!(item_count(&world, PLAYER, POTION), 3);
    let out = drain(&mut rx);
    assert_eq!(result_of(&out), Some((1, 2, 1, vec![(POTION, 3)])));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_HAVE_OBTAINED_S1_X_S2
    ));
    let r = world
        .objects
        .get_component::<AutoPeelRequest>(&PLAYER)
        .unwrap();
    assert!(!r.processing);
}

/// After the last box, the next peel reaches the handler, whose destroy
/// fails: `INCORRECT_ITEM_COUNT_2` and a false result.
#[test]
fn a_peel_past_the_last_box_fails_in_the_handler() {
    let (mut world, mut rx, oid) = peel_world(1, potions());
    ready(&mut world, oid);
    peel(&mut world, oid, 2, 2);
    drain(&mut rx);
    peel(&mut world, oid, 2, 1);
    let out = drain(&mut rx);
    assert!(has_sm(&out, server_packets::sm_ids::INCORRECT_ITEM_COUNT_2));
    assert_eq!(result_of(&out), Some((0, 2, 1, vec![])));
    assert!(
        world.objects.has_component::<AutoPeelRequest>(&PLAYER),
        "kept"
    );
}

/// Stop closes the request with Java's two packets; death does the same.
#[test]
fn stop_and_death_close_the_request() {
    let (mut world, mut rx, oid) = peel_world(2, potions());
    ready(&mut world, oid);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_STOP_ITEM_AUTO_PEEL, &[0]),
    );
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, 0x307) && p[3] == 1));
    assert_eq!(ready_answer(&out), Some((0, 0)));
    assert!(!world.objects.has_component::<AutoPeelRequest>(&PLAYER));

    ready(&mut world, oid);
    drain(&mut rx);
    crate::game_loop::combat::death::player_do_die(&mut world, PLAYER, 0);
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, 0x307)));
    assert!(!world.objects.has_component::<AutoPeelRequest>(&PLAYER));
}

/// While peeling, using a box by hand does nothing; with the window shut a
/// box answers the closed-window result.
#[test]
fn use_item_waits_for_the_peel_and_answers_when_shut() {
    let (mut world, mut rx, oid) = peel_world(2, potions());
    ready(&mut world, oid);
    items::handle_use_item(&mut world, 1, &use_item_body(oid));
    assert_eq!(item_count(&world, PLAYER, BOX), 2);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_STOP_ITEM_AUTO_PEEL, &[0]),
    );
    drain(&mut rx);
    items::handle_use_item(&mut world, 1, &use_item_body(oid));
    assert_eq!(item_count(&world, PLAYER, BOX), 1);
    assert_eq!(
        result_of(&drain(&mut rx)),
        Some((1, 0, 0, vec![(POTION, 3)]))
    );
}

/// A product with an enchant range comes out enchanted, gets its own
/// update, and the "+S1 S2" message.
#[test]
fn an_enchanted_product_is_enchanted() {
    let (mut world, mut rx, oid) = peel_world(
        1,
        vec![CapsuledItem {
            item_id: SWORD,
            min: 1,
            max: 1,
            chance: 100_000,
            min_enchant: 3,
            max_enchant: 3,
        }],
    );
    items::handle_use_item(&mut world, 1, &use_item_body(oid));
    let sword = item_oid(&world, PLAYER, SWORD);
    assert_eq!(enchant_level(&world, PLAYER, sword), Some(3));
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_HAVE_OBTAINED_S1_S2
    ));
}
