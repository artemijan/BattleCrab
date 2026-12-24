//! Round 24 backlog: the quests slice
//! (docs/salvation/parity-audit-2026-12-24-round24-backlog-quests.md).

use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;

const NO_QUEST: &str = "You are either not on a quest that involves this NPC";
const PARTNER: i32 = 0x4783_9200;

/// The Dimensional Warp: Java runs `getRandomPartyMemberState(member, 1, 3,
/// npc)` once per party member, so each run credits one pick. With both
/// runs pinned to the first candidate, the first run's own member takes
/// both credits.
#[test]
fn dimensional_warp_credits_one_random_member_per_party_member() {
    const PART_1: &str = "Q10801_TheDimensionalWarpPart1";
    const BUGBEAR: i32 = 23465;
    let (mut world, _rx) = ti_world(99);
    let _partner_rx = ingame_player(&mut world, 2, PARTNER, SPOT.0, SPOT.1, SPOT.2);
    set_level(&mut world, PARTNER, 99);
    make_party(&mut world, &[PLAYER, PARTNER], LootRule::FindersKeepers);
    give_quest(&mut world, PLAYER, PART_1, "1");
    give_quest(&mut world, PARTNER, PART_1, "1");
    let mob = npc_here(&mut world, BUGBEAR);
    // Run 1 (member A): candidates [A, A, A, B], roll 0 → A.
    // Run 2 (member B): candidates [B, B, B, A], roll 3 → A.
    world.force_rolls([0, 3]);
    crate::game_loop::quests::notify_kill(&mut world, PLAYER, mob, BUGBEAR, false);
    let first = crate::game_loop::party::party_members(&world, PLAYER).unwrap()[0];
    let other = if first == PLAYER { PARTNER } else { PLAYER };
    let var = format!("killed_{BUGBEAR}");
    assert_eq!(quest_var_int(&world, first, PART_1, &var), 2);
    assert_eq!(quest_var_int(&world, other, PART_1, &var), 0);
}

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
    const Q10766: &str = "Q10766_ANewCraft";
    const AIR_STONE: i32 = 39461;
    const WINDY_HEALING_POTION_1: i32 = 39466;
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q10766, "3");
    inventory::add_inventory_item(&mut world, PLAYER, AIR_STONE, 1);
    inventory::add_inventory_item(&mut world, PLAYER, WINDY_HEALING_POTION_1, 1);
    crate::game_loop::quests::drain_item_events(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q10766), Some(4));
}

/// 13's accept pressed again once under way shows its page and gives no
/// second package (Java gives one at every press: J, fixed).
#[test]
fn a_stale_accept_that_gives_an_item_shows_the_page_only() {
    const Q13: &str = "Q00013_ParcelDelivery";
    const PACKAGE: i32 = 7263;
    let (mut world, mut rx) = ti_world(74);
    give_quest(&mut world, PLAYER, Q13, "1");
    let fundin = npc_here(&mut world, 31274);
    drain(&mut rx);
    event(&mut world, fundin, Q13, "31274-02.html");
    let page = any_html(&mut rx);
    assert!(!page.is_empty() && !page.contains(NO_QUEST), "{page}");
    assert_eq!(item_count(&world, PLAYER, PACKAGE), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q13), Some(1));
}
