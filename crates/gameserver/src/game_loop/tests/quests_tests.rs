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
use commons::number::ToNumber;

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

fn npc_oids<const N: usize>() -> [i32; N] {
    std::array::from_fn(|i| NPC_OID + i.to_i32())
}

#[track_caller]
fn accept_quest(world: &mut World, npc: i32, quest: &str, button: &str) {
    talk(world, npc, quest);
    event(world, npc, quest, button);
    let cond = quest_cond(world, 3001, quest);
    assert_eq!(cond, Some(1), "{quest} starts at {button}");
}

#[track_caller]
fn walk_dialog(world: &mut World, quest: &str, buttons: &[(i32, &str, i32)]) {
    for &(npc, button, step) in buttons {
        event(world, npc, quest, button);
        let cond = quest_cond(world, 3001, quest);
        assert_eq!(cond, Some(step), "{quest} after {button}");
    }
}

#[track_caller]
fn assert_first_kill_brings(
    world: &mut World,
    (quest, button): (&str, &str),
    (npc_id, level): (i32, i32),
    (item, count): (i32, i64),
    label: &str,
) {
    register_npc(world, npc_id, "Monster", level);
    accept_quest(world, NPC_OID, quest, button);
    kill_mob(world, NPC_OID + 2, npc_id, level, 0);
    assert_eq!(item_count(world, 3001, item), count, "{label}");
}

#[track_caller]
fn assert_last_kill_ends_step(
    world: &mut World,
    (quest, step): (&str, i32),
    (mob, npc_id, level): (i32, i32, i32),
    (items, cap): (&[(i32, i32)], i64),
    label: &str,
) {
    for (i, &(oid, item)) in items.iter().enumerate() {
        give_item(world, 3001, oid, item, if i == 0 { cap - 1 } else { cap });
    }
    kill_mob(world, mob, npc_id, level, 0);
    assert_eq!(item_count(world, 3001, items[0].1), cap, "{label}");
    let cond = quest_cond(world, 3001, quest);
    assert_eq!(cond, Some(step), "{quest}: {label}");
}

fn complete_quest(world: &mut World, player: i32, quest: &str) {
    let quests = world.comp_mut::<model::components::social::Quests>(player);
    quests.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}
