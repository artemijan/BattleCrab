//! Round 22 parity: quests batch 12 — Dimensional Warp, Annihilated Plains,
//! Embryo, Teredor (`docs/salvation/parity-audit-2026-12-24-round22-quests-b12-warp-embryo.md`).

use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;
use crate::game_loop::quests::dispatch::notify_kill;

const Q459: &str = "Q00459_TheVillainOfTheUndergroundMineTeredor";
const Q460: &str = "Q00460_PreciousResearchMaterial";
const Q10447: &str = "Q10447_TimingIsEverything";
const FILAUR: i32 = 30535;
const TEREDOR: i32 = 25785;
const PROOF_OF_FIDELITY: i32 = 19450;
const TEREDOR_EGG_FRAGMENT: i32 = 17735;
const NERVA_ORC_RAIDER: i32 = 23314;
const NARVAS_PRISON_KEY: i32 = 36665;

/// Q459: Java's range test for Teredor's death leaves the height out, so a
/// member right above (or below) him still has it counted.
#[test]
fn q459_teredor_counts_a_member_far_above_him() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q459, "1");
    let teredor = npc_here(&mut world, TEREDOR);
    set_position(&mut world, PLAYER, (SPOT.0, SPOT.1, SPOT.2 + 2500));
    notify_kill(&mut world, PLAYER, teredor, TEREDOR, false);
    assert_eq!(quest_cond(&world, PLAYER, Q459), Some(2));
}

/// Q460: Filaur takes the fragments only with all twenty of them, as Java's
/// talk asks; his button is held to the same.
#[test]
fn q460_filaur_wants_the_twenty_fragments() {
    let (mut world, mut rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q460, "2");
    let filaur = npc_here(&mut world, FILAUR);
    give_item(&mut world, PLAYER, 990_001, TEREDOR_EGG_FRAGMENT, 19);
    assert!(!page(&mut world, &mut rx, filaur, Q460).contains("What's that you're holding"));
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_FIDELITY), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q460), Some(2));

    give_item(&mut world, PLAYER, 990_002, TEREDOR_EGG_FRAGMENT, 1);
    assert!(page(&mut world, &mut rx, filaur, Q460).contains("What's that you're holding"));
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_FIDELITY), 3);
    assert_eq!(item_count(&world, PLAYER, TEREDOR_EGG_FRAGMENT), 0);
}

/// Q10447: a killer out of range of the orc brings no key at all.
#[test]
fn q10447_a_killer_out_of_range_brings_nothing() {
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10447, "1");
    let orc = npc_here(&mut world, NERVA_ORC_RAIDER);
    set_position(&mut world, PLAYER, (SPOT.0 + 5000, SPOT.1, SPOT.2));
    world.force_rolls([0, 0]);
    notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
    assert_eq!(world.forced_rolls_len(), 2, "no roll reached");
    assert_eq!(item_count(&world, PLAYER, NARVAS_PRISON_KEY), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q10447), Some(1));
}

/// Q10447: the quest key is `giveItemRandomly(…, 0.1)`: a draw of 0.1 gives
/// it and moves the quest on.
#[test]
fn q10447_the_quest_key_drops_at_ten_percent() {
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10447, "1");
    let orc = npc_here(&mut world, NERVA_ORC_RAIDER);
    world.force_rolls([100_000]);
    notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
    assert_eq!(item_count(&world, PLAYER, NARVAS_PRISON_KEY), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10447), Some(2));
}

/// Q10447: the stray key is three in ten thousand (J, fixed: Java's
/// `getRandom(100) < 0.03` is one in a hundred), and one who already holds
/// a key moves on at the next kill, as `giveItemRandomly`'s limit has it.
#[test]
fn q10447_the_stray_key_is_rare_and_a_held_key_counts() {
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10447, "1");
    let orc = npc_here(&mut world, NERVA_ORC_RAIDER);
    world.force_rolls([100_001, 3]);
    notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
    assert_eq!(item_count(&world, PLAYER, NARVAS_PRISON_KEY), 0);

    world.force_rolls([100_001, 2]);
    notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
    assert_eq!(item_count(&world, PLAYER, NARVAS_PRISON_KEY), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10447), Some(1));

    world.force_rolls([999_999]);
    notify_kill(&mut world, PLAYER, orc, NERVA_ORC_RAIDER, false);
    assert_eq!(item_count(&world, PLAYER, NARVAS_PRISON_KEY), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10447), Some(2));
}
