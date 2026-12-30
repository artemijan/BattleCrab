//! Quest and quest-adjacent tests, split by the dist's own quest-number
//! blocks; the helpers every block needs live here.

mod alliance_master;
mod class_quests;
mod engine;
mod fishing;
mod high_level;
mod hunting;
mod quest_buttons_tests;
mod quest_rewards_tests;
mod shops;
mod story;
mod trials;
mod tutorial;

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::shop;
use crate::game_loop::{npc, quests};

/// Player 3001 (client 1) of `level` beside `npcs` (oid, npc id), with `items`
/// (id, name, a quest item) declared.
fn quest_world(
    level: i32,
    npcs: &[(i32, i32)],
    items: &[(i32, &str, bool)],
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(&mut world, items);
    for &(oid, npc) in npcs {
        add_test_npc(&mut world, oid, npc, "Folk", level, 100, 200, 0);
    }
    let rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    set_level(&mut world, 3001, level);
    (world, rx)
}

/// `story::complete` for any player.
fn complete_quest(world: &mut World, player: i32, quest: &str) {
    let quests = world.comp_mut::<model::components::social::Quests>(player);
    quests.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}
