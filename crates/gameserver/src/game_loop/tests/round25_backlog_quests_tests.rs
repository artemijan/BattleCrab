//! Round 25 backlog: the quests slice
//! (docs/salvation/parity-audit-2026-12-24-round25-backlog-quests.md).

use super::freya_line_tests::{beside, seconds};
use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;
use crate::game_loop::character::inventory;

const NO_QUEST: &str = "You are either not on a quest that involves this NPC";
const PARTNER: i32 = 0x4783_9200;

/// 451's accept pressed again once under way shows its page and gives no
/// more beads (Java gives five at every press: J, fixed).
#[test]
fn a_stale_accept_with_a_gift_shows_the_page_only() {
    const Q451: &str = "Q00451_LuciensAltar";
    const REPLENISHED_BEAD: i32 = 14877;
    let (mut world, mut rx) = ti_world(80);
    give_quest(&mut world, PLAYER, Q451, "1");
    let daichir = npc_here(&mut world, 30537);
    drain(&mut rx);
    event(&mut world, daichir, Q451, "30537-05.htm");
    let page = any_html(&mut rx);
    assert!(!page.is_empty() && !page.contains(NO_QUEST), "{page}");
    assert_eq!(item_count(&world, PLAYER, REPLENISHED_BEAD), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q451), Some(1));
}

/// A shared daily (485, through `scripts/quests/adventurer_daily_hunt.rs`): the accept
/// pressed again shows its page, as Java's plain case does.
#[test]
fn a_stale_accept_in_a_shared_file_shows_its_page() {
    const Q485: &str = "Q00485_HotSpringWater";
    let (mut world, mut rx) = ti_world(70);
    give_quest(&mut world, PLAYER, Q485, "1");
    let adventurer = npc_here(&mut world, 32327);
    drain(&mut rx);
    event(&mut world, adventurer, Q485, "32327-04.htm");
    let page = any_html(&mut rx);
    assert!(!page.is_empty() && !page.contains(NO_QUEST), "{page}");
    assert_eq!(quest_cond(&world, PLAYER, Q485), Some(1));
}

/// A Lionel quest's accept answers a re-press only while the hunter's list
/// is held, as Java's `hasItem` case.
#[test]
fn a_stale_lionel_accept_wants_the_hunters_list() {
    const Q10876: &str = "Q10876_LeadersGrace";
    const LIONEL_HUNTERS_LIST_PART_4: i32 = 47829;
    let (mut world, mut rx) = ti_world(99);
    give_quest(&mut world, PLAYER, Q10876, "1");
    let lionel = npc_here(&mut world, 34138);
    drain(&mut rx);
    event(&mut world, lionel, Q10876, "34138-04.html");
    assert_eq!(any_html(&mut rx), "", "no list, no page");
    give_item(
        &mut world,
        PLAYER,
        0x4783_9300,
        LIONEL_HUNTERS_LIST_PART_4,
        1,
    );
    drain(&mut rx);
    event(&mut world, lionel, Q10876, "34138-04.html");
    let page = any_html(&mut rx);
    assert!(!page.is_empty() && !page.contains(NO_QUEST), "{page}");
    assert_eq!(quest_cond(&world, PLAYER, Q10876), Some(1));
}

/// A stackable item traded to a player without a stack of it is a new
/// instance there (`ON_ITEM_CREATE` as well as the add); onto a stack they
/// already hold it only grows it, and Java fires nothing.
#[test]
fn a_traded_stack_is_a_new_instance_unless_it_merges() {
    const AIR_STONE: i32 = 39461;
    let (mut world, _rx) = ti_world(85);
    let _partner_rx = ingame_player(&mut world, 2, PARTNER, SPOT.0, SPOT.1, SPOT.2);
    inventory::add_inventory_item(&mut world, PARTNER, AIR_STONE, 5);
    world.pending_item_events.clear();
    let src = world
        .objects
        .get_component::<model::inventory::Inventory>(&PARTNER)
        .and_then(|inv| inv.first_of_item(AIR_STONE).cloned())
        .unwrap();
    inventory::give_transferred_item(&mut world, PLAYER, &src, 1);
    assert_eq!(world.pending_item_events, vec![(PLAYER, AIR_STONE, true)]);
    world.pending_item_events.clear();
    inventory::give_transferred_item(&mut world, PLAYER, &src, 1);
    assert!(world.pending_item_events.is_empty(), "merged");
    assert_eq!(item_count(&world, PLAYER, AIR_STONE), 2);
}

/// Q454: an auto-attack blow on the soldier calms him (script value 1) and
/// he gasps two seconds later; a skill's hit is not `ON_CREATURE_ATTACKED`.
#[test]
fn q454_a_struck_soldier_gasps() {
    const SOLDIER: i32 = 32738;
    const GASP: i32 = 1_620_046;
    let (mut world, mut rx) = ti_world(84);
    let soldier = beside(&mut world, SOLDIER);
    let script_value = |world: &World| {
        world
            .objects
            .get_component::<model::npc::Npc>(&soldier)
            .unwrap()
            .script_value
    };
    combat::npc_receive_damage(&mut world, soldier, PLAYER, 10.0, combat::DamageHit::SKILL);
    assert_eq!(script_value(&world), 0, "a skill is not an attack");
    drain(&mut rx);
    combat::npc_receive_damage(
        &mut world,
        soldier,
        PLAYER,
        10.0,
        combat::DamageHit::default(),
    );
    assert_eq!(script_value(&world), 1);
    assert!(!says(&drain(&mut rx), GASP), "not yet");
    seconds(&mut world, 3);
    assert!(says(&drain(&mut rx), GASP));
}

/// Saving Santa: a first or second lost round has the turkey say one of the
/// four lines Java's comment names, "Have you done nothing but
/// rock-paper-scissors??" (1800730) among them.
#[test]
fn the_turkeys_lost_round_lines_are_the_four() {
    use super::seasonal_event_tests::{ME, begin, setup_at};
    const THOMAS: i32 = 13183;
    const PLAYERS_CHOICE: i32 = 23019;
    const WINS: i32 = 23022;
    let (mut world, _db, mut rx) = setup_at(118_035, -126_003, -2585);
    begin(&mut world, "SavingSanta");
    advance_ticks(&mut world, 12);
    let thomas = world.npcs_with_id(THOMAS)[0];
    // Rock against his scissors: a win for the player.
    let rock = world
        .data
        .skill_data
        .get(PLAYERS_CHOICE, 2)
        .cloned()
        .unwrap();
    game_loop::skills::effects::apply_skill_effects(&mut world, ME, ME, &rock);
    world.saving_santa.set_choice(1);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    drain(&mut rx);
    let mut heard = std::collections::BTreeSet::new();
    for _ in 0..60 {
        game_loop::skills::effects::handle_buff_expire(&mut world, ME, WINS);
        game_loop::quests::notify_spell_finished(&mut world, thomas, THOMAS, 6100, thomas);
        let out = drain(&mut rx);
        for line in 1_800_718..=1_800_747 {
            if says(&out, line) {
                heard.insert(line);
            }
        }
    }
    let four: std::collections::BTreeSet<i32> = (1_800_727..=1_800_730).collect();
    assert_eq!(heard, four);
}
