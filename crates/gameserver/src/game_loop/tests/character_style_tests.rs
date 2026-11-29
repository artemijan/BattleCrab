//! Character styles (0x2CF-0x2D2, 0x2D5) on the dist data, and the looks,
//! kill effect and chat background they drive.

use super::*;
use crate::model::components::player::PlayerVariables;

const PLAYER: i32 = 9855;
const SWORD: i32 = 69;
/// "White Day - One-handed Sword": a SWORD look, 37689.
const SWORD_STYLE: i32 = 2;
const SWORD_STYLE_ITEM: i32 = 104682;

fn style_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.character_styles =
        crate::data::character_styles_data::CharacterStylesData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4700_0000..0x4700_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    world
        .objects
        .add_components(&PLAYER, PlayerVariables::default());
    drain(&mut rx);
    (world, rx)
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn var(world: &World, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&PLAYER)
        .and_then(|v| v.0.get(key).cloned())
}

fn set_var(world: &mut World, key: &str, value: &str) {
    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .0
        .insert(key.into(), value.into());
}

/// One list per category; the weapon's carries both dual slots.
#[test]
fn the_list_sends_every_category() {
    let (mut world, mut rx) = style_world();
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_LIST, &[]),
    );
    let lists: Vec<Vec<u8>> = drain(&mut rx)
        .into_iter()
        .filter(|p| is_ex(p, 0x3B9))
        .collect();
    assert_eq!(lists.len(), 4);
    let weapon = &lists[0];
    assert_eq!(i32::from_le_bytes(weapon[3..7].try_into().unwrap()), 0);
    assert_eq!(
        i32::from_le_bytes(weapon[7..11].try_into().unwrap()),
        57,
        "swap cost"
    );
    assert_eq!(
        i32::from_le_bytes(weapon[19..23].try_into().unwrap()),
        2,
        "two slots"
    );
    let armor = &lists[3];
    assert_eq!(i32::from_le_bytes(armor[19..23].try_into().unwrap()), 1);
}

/// Registering pays the chosen cost and unlocks the style; without the item
/// it is refused.
#[test]
fn register_pays_and_unlocks() {
    let (mut world, mut rx) = style_world();
    let body = ints(&[0, SWORD_STYLE, SWORD_STYLE_ITEM]);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_REGIST, &body),
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS
    ));
    assert!(out.iter().any(|p| is_ex(p, 0x3BA) && p[3..11] == [0; 8]));

    inventory::add_inventory_item(&mut world, PLAYER, SWORD_STYLE_ITEM, 1).unwrap();
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_REGIST, &body),
    );
    assert_eq!(item_count(&world, PLAYER, SWORD_STYLE_ITEM), 0);
    assert_eq!(
        var(&world, "AVAILABLE_CHARACTER_STYLES_APPEARANCE_WEAPON").as_deref(),
        Some("2")
    );
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, 0x3BA) && p[3..11] == ints(&[1, SWORD_STYLE])[..])
    );
    assert!(out.iter().any(|p| is_ex(p, 0x3B9)), "the list again");
}

/// Selecting pays the swap cost, stores the slot's style, and the worn sword
/// shows the look.
#[test]
fn select_shows_the_weapon_look() {
    let (mut world, mut rx) = style_world();
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    let body = ints(&[0, SWORD_STYLE]);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_SELECT, &body),
    );
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_REQUIRED_ITEMS
    ));
    assert_eq!(
        var(&world, "ACTIVE_CHARACTER_STYLE_APPEARANCE_WEAPON_0"),
        None
    );

    inventory::add_inventory_item(&mut world, PLAYER, 57, 5).unwrap();
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_SELECT, &body),
    );
    assert_eq!(item_count(&world, PLAYER, 57), 4);
    assert_eq!(
        var(&world, "ACTIVE_CHARACTER_STYLE_APPEARANCE_WEAPON_0").as_deref(),
        Some("2")
    );
    let look = crate::game_loop::character::character_style::style_look(&world, PLAYER);
    assert_eq!(look.rhand, Some(37689));
    assert_eq!(look.chest, None);
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, 0x3BB)));
    assert!(out.iter().any(|p| is_ex(p, 0x159)), "the equip slots");
}

/// A dagger look does not dress a sword.
#[test]
fn a_look_needs_its_weapon_type() {
    let (mut world, _rx) = style_world();
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    set_var(
        &mut world,
        "ACTIVE_CHARACTER_STYLE_APPEARANCE_WEAPON_0",
        "1",
    );
    let look = crate::game_loop::character::character_style::style_look(&world, PLAYER);
    assert_eq!(look.rhand, None);
}

/// Favorites are a list of their own.
#[test]
fn favorite_adds_and_removes() {
    let (mut world, mut rx) = style_world();
    let mut body = ints(&[0, SWORD_STYLE]);
    body.push(1);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_UPDATE_FAVORITE, &body),
    );
    assert_eq!(
        var(&world, "FAVORITE_CHARACTER_STYLES_APPEARANCE_WEAPON").as_deref(),
        Some("2")
    );
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, 0x3BC)));
    *body.last_mut().unwrap() = 0;
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_UPDATE_FAVORITE, &body),
    );
    assert_eq!(
        var(&world, "FAVORITE_CHARACTER_STYLES_APPEARANCE_WEAPON"),
        None
    );
}

/// Unregistering takes the extraction cost, clears the active style and the
/// unlock. With the weapon slot's active style never set, Java throws after
/// the cost, and so the port stops there.
#[test]
fn unregister_takes_the_cost_and_the_unlock() {
    let (mut world, mut rx) = style_world();
    set_var(
        &mut world,
        "AVAILABLE_CHARACTER_STYLES_APPEARANCE_WEAPON",
        "2",
    );
    inventory::add_inventory_item(&mut world, PLAYER, SWORD_STYLE_ITEM, 2).unwrap();
    drain(&mut rx);
    let body = ints(&[0, SWORD_STYLE]);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_UNREGIST, &body),
    );
    assert_eq!(
        item_count(&world, PLAYER, SWORD_STYLE_ITEM),
        1,
        "the cost went"
    );
    assert!(
        drain(&mut rx).iter().all(|p| !is_ex(p, 0x3C2)),
        "then Java's throw"
    );
    assert_eq!(
        var(&world, "AVAILABLE_CHARACTER_STYLES_APPEARANCE_WEAPON").as_deref(),
        Some("2")
    );

    set_var(
        &mut world,
        "ACTIVE_CHARACTER_STYLE_APPEARANCE_WEAPON_0",
        "2",
    );
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_CHARACTER_STYLE_UNREGIST, &body),
    );
    assert_eq!(item_count(&world, PLAYER, SWORD_STYLE_ITEM), 0);
    assert_eq!(
        var(&world, "ACTIVE_CHARACTER_STYLE_APPEARANCE_WEAPON_0").as_deref(),
        Some("0")
    );
    assert_eq!(
        var(&world, "AVAILABLE_CHARACTER_STYLES_APPEARANCE_WEAPON"),
        None
    );
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, 0x3C2) && p[3] == 1));
}

/// A kill effect plays on the victim; the chat background rides the say tail.
#[test]
fn kill_effect_and_chat_background() {
    let (mut world, _rx) = style_world();
    let mut victim_rx = ingame_player(&mut world, 2, 9856, 0, 0, 0);
    drain(&mut victim_rx);
    set_var(&mut world, "ACTIVE_CHARACTER_STYLE_KILL_EFFECT", "1");
    crate::game_loop::character::character_style::on_kill(&world, PLAYER, 9856);
    let out = drain(&mut victim_rx);
    let msu = out
        .iter()
        .find(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .unwrap();
    assert_eq!(i32::from_le_bytes(msu[5..9].try_into().unwrap()), 9856);
    assert_eq!(i32::from_le_bytes(msu[13..17].try_into().unwrap()), 40623);

    set_var(&mut world, "ACTIVE_CHARACTER_STYLE_CHAT_BACKGROUND", "3");
    let tail = crate::game_loop::social::chat::player_say_tail(
        &world,
        PLAYER,
        crate::enums::ChatType::General,
    )
    .unwrap();
    assert_eq!(tail.chat_background, 3);
}
