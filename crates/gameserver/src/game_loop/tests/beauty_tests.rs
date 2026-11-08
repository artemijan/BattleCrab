//! The beauty shop (`RequestShowBeautyList`, `RequestRegistBeauty`,
//! `RequestShowResetShopList`).

use super::*;
use crate::data::beauty_shop_data::{BeautyData, BeautyItem};
use crate::data::item_data::ADENA_ID;
use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::character::beauty::BEAUTY_TICKET_ID;
use crate::game_loop::helpers;
use crate::model::components::player::{VISUAL_FACE_VAR, VISUAL_HAIR_COLOR_VAR, VISUAL_HAIR_VAR};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const P: i32 = 100;

fn item(id: i32, adena: i32, reset: i32, tickets: i32) -> BeautyItem {
    BeautyItem {
        id,
        adena,
        reset_adena: reset,
        beauty_shop_ticket: tickets,
        colors: Vec::new(),
    }
}

fn shop(adena: i64, tickets: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, _db, _l) = test_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    for id in [ADENA_ID, BEAUTY_TICKET_ID] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id: id,
            is_stackable: true,
            ..Default::default()
        });
    }
    let race = 0;
    let mut hair = item(10003, 0, 1000, 4);
    hair.colors = vec![item(101, 300, 50, 0)];
    let data = BeautyData {
        hairs: vec![hair, item(10001, 1500, 1000, 0)],
        faces: vec![item(20001, 0, 200, 2)],
    };
    world.data.beauty_shop.races = vec![race];
    world.data.beauty_shop.by_sex = [Some(data.clone()), Some(data)];
    let mut rx = ingame_player(&mut world, 1, P, 0, 0, 0);
    world.objects.get_component_mut::<Player>(&P).unwrap().race = race;
    for (id, n) in [(ADENA_ID, adena), (BEAUTY_TICKET_ID, tickets)] {
        if n > 0 {
            inventory::add_inventory_item(&mut world, P, id, n);
        }
    }
    drain(&mut rx);
    (world, rx)
}

fn ids(hair: i32, face: i32, color: i32) -> Vec<u8> {
    [hair, face, color]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

/// The reply's (type, result, hair, face, colour), after the two longs.
fn reply(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<Vec<i32>> {
    let pkt = find_ex_opcode(rx, opcodes::EX_RESPONSE_BEAUTY_REGIST_RESET)?;
    Some(
        pkt[19..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| i32::from_le_bytes(c))
            .collect(),
    )
}

fn count(world: &World, id: i32) -> i64 {
    inventory::count_of(world, P, id)
}

/// **The list carries the purse, the type and the ids.**
#[test]
fn the_list_shows_the_ids() {
    let (mut world, mut rx) = shop(5000, 3);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_SHOW_REGIST_BEAUTY, &0i32.to_le_bytes()),
    );
    let pkt = find_ex_opcode(&mut rx, opcodes::EX_RESPONSE_BEAUTY_LIST).unwrap();
    assert_eq!(i64::from_le_bytes(pkt[3..11].try_into().unwrap()), 5000);
    assert_eq!(i64::from_le_bytes(pkt[11..19].try_into().unwrap()), 3);
    let rest: Vec<i32> = pkt[19..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect();
    assert_eq!(rest, [0, 2, 10003, 1, 10001, 1, 0]);
}

/// **A change pays tickets and adena, sets the look and answers it.**
#[test]
fn a_change_pays_and_sets_the_look() {
    let (mut world, mut rx) = shop(5000, 6);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(10003, 20001, 101)),
    );
    assert_eq!(reply(&mut rx).unwrap(), [0, 1, 10003, 20001, 101]);
    assert_eq!(count(&world, BEAUTY_TICKET_ID), 0);
    assert_eq!(count(&world, ADENA_ID), 4700);
    assert_eq!(
        helpers::player_var_int(&world, P, VISUAL_HAIR_VAR, 0),
        10003
    );
    // The same hair again is free; the colour is charged again.
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(10003, 0, 101)),
    );
    assert_eq!(reply(&mut rx).unwrap()[1], 1);
    assert_eq!(count(&world, ADENA_ID), 4400);
}

/// **An unknown hair or too little in the purse fails with the face list.**
#[test]
fn a_change_fails_with_the_face_list() {
    let (mut world, mut rx) = shop(1000, 0);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(99, 0, 0)),
    );
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_RESPONSE_BEAUTY_LIST))
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(10001, 0, 0)),
    );
    assert_eq!(reply(&mut rx).unwrap()[..2], [0, 0]);
    assert_eq!(count(&world, ADENA_ID), 1000);
    assert!(helpers::player_var(&world, P, VISUAL_HAIR_VAR).is_none());
}

/// **The reset charges every id sent and removes the look.**
#[test]
fn the_reset_charges_and_removes_the_look() {
    let (mut world, mut rx) = shop(2000, 0);
    for key in [VISUAL_HAIR_VAR, VISUAL_HAIR_COLOR_VAR, VISUAL_FACE_VAR] {
        helpers::set_player_var_int(&mut world, P, key, 7);
    }
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_RESET_BEAUTY, &ids(10003, 20001, 101)),
    );
    assert_eq!(reply(&mut rx).unwrap()[..2], [1, 1]);
    assert_eq!(count(&world, ADENA_ID), 2000 - 1250);
    assert!(helpers::player_var(&world, P, VISUAL_FACE_VAR).is_none());
}

/// **A race with no data: no list, and a change naming nothing succeeds
/// for free and still sets the colour.**
#[test]
fn a_race_without_data() {
    let (mut world, mut rx) = shop(0, 0);
    world.data.beauty_shop.races.clear();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_SHOW_REGIST_BEAUTY, &0i32.to_le_bytes()),
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(10003, 0, 0)),
    );
    assert!(drain(&mut rx).is_empty());
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_REQUEST_REGIST_BEAUTY, &ids(0, 0, 105)),
    );
    assert_eq!(reply(&mut rx).unwrap()[..2], [0, 1]);
    assert_eq!(
        helpers::player_var_int(&world, P, VISUAL_HAIR_COLOR_VAR, 0),
        105
    );
}
