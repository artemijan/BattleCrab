//! The quests that listen for items: `ON_PLAYER_ITEM_ADD` and
//! `ON_ITEM_CREATE`.

use super::*;
use crate::game_loop::testutils::story::{MATE, PLAYER, SPOT, give_quest, ti_world};

const Q10766: &str = "Q10766_ANewCraft";
const AIR_STONE: i32 = 39461;
const WINDY_HEALING_POTION_1: i32 = 39466;

/// An item that reaches the player any other way (a GM's, a trade) still
/// runs 743's `ON_PLAYER_ITEM_ADD` listener, at the end of the tick as
/// Java's `notifyEventAsync`.
#[test]
fn an_item_from_anywhere_runs_the_item_add_listener() {
    const Q743: &str = "Q00743_AtTheAltarOfOblivion";
    const ESSENCE_OF_EVIL_THOUGHTS: i32 = 48006;
    let (mut world, _rx) = ti_world(102);
    give_quest(&mut world, PLAYER, Q743, "1");
    inventory::add_inventory_item(&mut world, PLAYER, ESSENCE_OF_EVIL_THOUGHTS, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q743), Some(1), "async");
    crate::game_loop::quests::drain_item_events(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q743), Some(2));
}

/// 10766's `ON_ITEM_CREATE` fires for a new instance made outside alchemy.
#[test]
fn a_new_instance_runs_the_item_create_listener() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q10766, "3");
    inventory::add_inventory_item(&mut world, PLAYER, AIR_STONE, 1);
    inventory::add_inventory_item(&mut world, PLAYER, WINDY_HEALING_POTION_1, 1);
    crate::game_loop::quests::drain_item_events(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(4));
}

/// Making the air stone, the potion already made, moves A New Craft on.
#[test]
fn a_new_craft_moves_on_when_the_stone_is_made() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q10766, "3");
    give_item(&mut world, PLAYER, 990_001, WINDY_HEALING_POTION_1, 1);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, WINDY_HEALING_POTION_1);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(3), "no stone yet");
    give_item(&mut world, PLAYER, 990_002, AIR_STONE, 1);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, AIR_STONE);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(4));
}

/// The thousandth of the last potion moves A Whole New Level of Alchemy on.
#[test]
fn the_last_potion_made_moves_the_alchemy_quest_on() {
    const Q10767: &str = "Q10767_AWholeNewLevelOfAlchemy";
    let (mut world, _rx) = ti_world(97);
    give_quest(&mut world, PLAYER, Q10767, "1");
    give_item(&mut world, PLAYER, 990_001, 39469, 1000);
    give_item(&mut world, PLAYER, 990_002, 39474, 1000);
    give_item(&mut world, PLAYER, 990_003, 39479, 999);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, 39479);
    assert_eq!(quest_cond(&world, PLAYER, Q10767), Some(1));
    give_item(&mut world, PLAYER, 990_004, 39479, 1);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, 39479);
    assert_eq!(quest_cond(&world, PLAYER, Q10767), Some(2));
}

/// A stackable item traded to a player without a stack of it is a new
/// instance there (`ON_ITEM_CREATE` as well as the add); onto a stack they
/// already hold it only grows it, and Java fires nothing.
#[test]
fn a_traded_stack_is_a_new_instance_unless_it_merges() {
    let (mut world, _rx) = ti_world(85);
    let _partner_rx = ingame_player(&mut world, 2, MATE, SPOT.0, SPOT.1, SPOT.2);
    inventory::add_inventory_item(&mut world, MATE, AIR_STONE, 5);
    world.pending_item_events.clear();
    let src = inv_item(&world, MATE, AIR_STONE).cloned().unwrap();
    inventory::give_transferred_item(&mut world, PLAYER, &src, 1);
    assert_eq!(world.pending_item_events, vec![(PLAYER, AIR_STONE, true)]);
    world.pending_item_events.clear();
    inventory::give_transferred_item(&mut world, PLAYER, &src, 1);
    assert!(world.pending_item_events.is_empty(), "merged");
    assert_eq!(item_count(&world, PLAYER, AIR_STONE), 2);
}
