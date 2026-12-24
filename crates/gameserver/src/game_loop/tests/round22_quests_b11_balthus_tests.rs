//! Round 22 parity: quests batch 11 — Balthus Knights, Herphah, Best Choice,
//! Blacksmith's Soul (`docs/salvation/parity-audit-2026-12-24-round22-quests-b11-balthus.md`).

use super::ertheia_tests::npc_log_counts;
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;

const Q10355: &str = "Q10355_BlacksmithsSoul1";
const Q10282: &str = "Q10282_ToTheSeedOfAnnihilation";
const Q10594: &str = "Q10594_FergasonsScheme";
const Q10766: &str = "Q10766_ANewCraft";
const Q10767: &str = "Q10767_AWholeNewLevelOfAlchemy";

/// Step 7 of Blacksmith's Soul - 1 counts every monster of the Enchanted
/// Valley, the ones Java's list leaves out included (J, fixed), and the
/// leaders; a monster from elsewhere does not count.
#[test]
fn blacksmiths_soul_counts_the_whole_enchanted_valley() {
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10355, "7");
    kill(&mut world, 23567); // Nymph Rose
    kill(&mut world, 19600); // Flower Bud
    kill(&mut world, 26102); // Dark Rider
    kill(&mut world, 23579); // Buoyant Seed, not on Java's list
    kill(&mut world, 23566); // the level-100 Nymph Rose, not on Java's list
    assert_eq!(quest_var_int(&world, PLAYER, Q10355, "KillCount"), 5);
    kill(&mut world, 23584); // not a valley monster
    assert_eq!(quest_var_int(&world, PLAYER, Q10355, "KillCount"), 5);
}

/// Klemis tells who is done that it is over, as Kbaldir does.
#[test]
fn klemis_has_a_page_for_who_is_done() {
    let (mut world, mut rx) = ti_world(85);
    complete(&mut world, Q10282);
    let klemis = npc_here(&mut world, 32734);
    drain(&mut rx);
    talk(&mut world, klemis, Q10282);
    assert!(any_html(&mut rx).contains("talk to <font color=\"LEVEL\">Ermian</font>"));
}

/// Fergason's kill count is sent again at login.
#[test]
fn fergasons_count_is_sent_at_login() {
    let (mut world, mut rx) = ti_world(97);
    give_quest(&mut world, PLAYER, Q10594, "4");
    world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(Q10594)
        .unwrap()
        .vars
        .insert("KILLED_COUNT".into(), "57".into());
    drain(&mut rx);
    game_loop::quests::notify_login(&mut world, 1, PLAYER);
    let log = find_ex_opcode(&mut rx, server_packets::opcodes::EX_QUEST_NPC_LOG_LIST)
        .expect("ExQuestNpcLogList");
    assert_eq!(npc_log_counts(&log).len(), 1);
    assert_eq!(npc_log_counts(&log)[0].1, 57);
}

/// Making the air stone, the potion already made, moves A New Craft on.
#[test]
fn a_new_craft_moves_on_when_the_stone_is_made() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q10766, "3");
    give_item(&mut world, PLAYER, 990_001, 39466, 1);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, 39466);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(3), "no stone yet");
    give_item(&mut world, PLAYER, 990_002, 39461, 1);
    game_loop::quests::notify_item_create(&mut world, 1, PLAYER, 39461);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(4));
}

/// The thousandth of the last potion moves A Whole New Level of Alchemy on.
#[test]
fn the_last_potion_made_moves_the_alchemy_quest_on() {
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
