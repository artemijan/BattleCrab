//! `Calculator` and `NicknameColor` with `RequestChangeNicknameEmote`.

use super::*;

const CALCULATOR: i32 = 4393;
const TITLE_ITEM: i32 = 13021;
const SPECIAL_TITLE_ITEM: i32 = 95892;

fn world_with(items: &[(i32, i64)]) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4100_0000..0x4100_0200;
    let mut rx = ingame_player_access(&mut world, 1, 3001, 0);
    for &(item_id, count) in items {
        inventory::add_inventory_item(&mut world, 3001, item_id, count).unwrap();
    }
    drain(&mut rx);
    (world, rx)
}

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&3001)
        .unwrap()
        .count_of(item_id)
}

fn oid_of(world: &World, item_id: i32) -> i32 {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&3001)
        .unwrap()
        .first_of_item(item_id)
        .unwrap()
        .object_id
}

/// The calculator opens the client's calculator and is not spent.
#[test]
fn the_calculator_opens_and_stays() {
    let (mut world, mut rx) = world_with(&[(CALCULATOR, 1)]);
    let oid = oid_of(&world, CALCULATOR);
    items::use_equipable_item(&mut world, 1, 3001, oid);
    let packets = drain(&mut rx);
    let calc = packets
        .iter()
        .find(|p| p[0] == server_packets::opcodes::SHOW_CALC)
        .expect("ShowCalculator");
    assert_eq!(
        i32::from_le_bytes(calc[1..5].try_into().unwrap()),
        CALCULATOR
    );
    assert_eq!(count(&world, CALCULATOR), 1);
}

fn emote_request(item_id: i32, color_num: i32, title: &str) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_i32(item_id);
    w.write_i32(color_num);
    let units: Vec<u16> = title.encode_utf16().collect();
    w.write_i16(units.len() as i16);
    for u in units {
        w.write_i16(u as i16);
    }
    w.into_bytes()
}

fn title_of(world: &World) -> (String, i32) {
    let p = world.objects.get_component::<Player>(&3001).unwrap();
    (p.title.clone(), p.title_color)
}

/// A title item opens the window; its answer spends one and sets the title
/// and the colour at `colorNum - 2` (`COLORS[3]`, Lilac, for 5).
#[test]
fn a_title_item_sets_the_title_and_colour() {
    let (mut world, mut rx) = world_with(&[(TITLE_ITEM, 2)]);
    let oid = oid_of(&world, TITLE_ITEM);
    items::use_equipable_item(&mut world, 1, 3001, oid);
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::EX
                && i16::from_le_bytes(p[1..3].try_into().unwrap())
                    == server_packets::opcodes::EX_CHANGE_NICKNAME_COLOR_ICON)
    );
    assert_eq!(count(&world, TITLE_ITEM), 2, "opening spends nothing");

    crate::game_loop::items::nickname_emote::handle_change_nickname_emote(
        &mut world,
        1,
        &emote_request(TITLE_ITEM, 5, "Hello"),
    );
    assert_eq!(title_of(&world), ("Hello".into(), 0xFA9AEE));
    assert_eq!(count(&world, TITLE_ITEM), 1);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_TITLE_HAS_BEEN_CHANGED
    ));
}

/// The special items read the table at `colorNum - 1`.
#[test]
fn a_special_title_item_reads_one_colour_higher() {
    let (mut world, _rx) = world_with(&[(SPECIAL_TITLE_ITEM, 1)]);
    crate::game_loop::items::nickname_emote::handle_change_nickname_emote(
        &mut world,
        1,
        &emote_request(SPECIAL_TITLE_ITEM, 5, "Hi"),
    );
    assert_eq!(title_of(&world), ("Hi".into(), 0xFF5D93));
}

/// **Java quirk**: `colorNum` 1 passes the range check, so a plain item
/// indexes -1 and throws after the item is spent and the title set: the
/// colour never changes.
#[test]
fn a_low_colour_spends_the_item_and_keeps_the_colour() {
    let (mut world, _rx) = world_with(&[(TITLE_ITEM, 1)]);
    let before = title_of(&world).1;
    crate::game_loop::items::nickname_emote::handle_change_nickname_emote(
        &mut world,
        1,
        &emote_request(TITLE_ITEM, 1, "Oops"),
    );
    assert_eq!(title_of(&world), ("Oops".into(), before));
    assert_eq!(count(&world, TITLE_ITEM), 0);
}

/// Without the item, or with a colour past the table, nothing happens.
#[test]
fn a_missing_item_or_colour_does_nothing() {
    let (mut world, _rx) = world_with(&[(TITLE_ITEM, 1)]);
    let before = title_of(&world);
    for body in [
        emote_request(SPECIAL_TITLE_ITEM, 5, "No"),
        emote_request(TITLE_ITEM, 17, "No"),
    ] {
        crate::game_loop::items::nickname_emote::handle_change_nickname_emote(&mut world, 1, &body);
    }
    assert_eq!(title_of(&world), before);
    assert_eq!(count(&world, TITLE_ITEM), 1);
}

fn color_request(color_num: i32, title: &str, item_id: i32) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_i32(color_num);
    w.write_string(title);
    w.write_i32(item_id);
    w.into_bytes()
}

/// `RequestChangeNicknameColor` spends a title item for `COLORS[colorNum]`
/// of the first ten; ten and up, or a non-title item, does nothing.
#[test]
fn the_old_colour_window_sets_the_title_and_colour() {
    use crate::game_loop::items::nickname_emote::handle_change_nickname_color;
    let (mut world, _rx) = world_with(&[(TITLE_ITEM, 2), (CALCULATOR, 1)]);
    handle_change_nickname_color(&mut world, 1, &color_request(10, "Ten", TITLE_ITEM));
    handle_change_nickname_color(&mut world, 1, &color_request(1, "Calc", CALCULATOR));
    assert_eq!(count(&world, TITLE_ITEM), 2);
    assert_eq!(count(&world, CALCULATOR), 1);
    assert_ne!(title_of(&world).0, "Calc");

    handle_change_nickname_color(&mut world, 1, &color_request(3, "Lilac", TITLE_ITEM));
    assert_eq!(title_of(&world), ("Lilac".into(), 0xFA9AEE));
    assert_eq!(count(&world, TITLE_ITEM), 1);
}

/// `RequestResetNickname` clears the title back to the default colour and
/// tells onlookers with `NicknameChanged`.
#[test]
fn the_reset_clears_the_title_and_colour() {
    let (mut world, mut rx) = world_with(&[(TITLE_ITEM, 1)]);
    crate::game_loop::items::nickname_emote::handle_change_nickname_color(
        &mut world,
        1,
        &color_request(0, "Pink", TITLE_ITEM),
    );
    drain(&mut rx);
    crate::game_loop::items::nickname_emote::handle_reset_nickname(&mut world, 1);
    assert_eq!(title_of(&world), (String::new(), 0xFFFF77));
    assert!(has_opcode(
        &drain(&mut rx),
        server_packets::opcodes::NICK_NAME_CHANGED
    ));
}
