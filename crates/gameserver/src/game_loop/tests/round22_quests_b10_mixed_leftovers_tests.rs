//! Round 22 parity: quests batch 10, mixed leftovers 60–99.

use super::talking_island_tests::{PLAYER, SPOT, complete, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;

const Q129: &str = "Q00129_PailakaDevilsLegacy";
const Q144: &str = "Q00144_PailakaInjuredDragon";
const Q645: &str = "Q00645_GhostsOfBatur";
const Q663: &str = "Q00663_SeductiveWhispers";
const Q902: &str = "Q00902_ReclaimOurEra";
const Q905: &str = "Q00905_RefinedDragonBlood";
const Q10504: &str = "Q10504_JewelOfAntharas";

const ADENA: i32 = 57;

fn dist_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(level);
    world.data.root = data::DIST_GAME.to_string();
    (world, rx)
}

fn q663_var(world: &World, name: &str) -> Option<String> {
    world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get(Q663))
        .and_then(|qs| qs.vars.get(name).cloned())
}

/// 663: a win's streak survives the next 50-bead deal, as in Java ("play
/// on" leads to the buy-in), so two wins in a row pay the two-win prize;
/// the port wiped the streak at every buy-in.
#[test]
fn q663_a_streak_runs_over_successive_deals() {
    let (mut world, _rx) = dist_world(50);
    world.cfg.rates.rate_quest_reward_adena = 1.0;
    let wilbert = npc_here(&mut world, 30846);
    talk(&mut world, wilbert, Q663);
    event(&mut world, wilbert, Q663, "30846-03.htm");
    give_item(&mut world, PLAYER, 990_663, 8766, 100);

    event(&mut world, wilbert, Q663, "30846-15.html");
    world.force_rolls([8]); // the moon 5: a win on the first draw
    event(&mut world, wilbert, Q663, "30846-16.html");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("1"));
    assert!(q663_var(&world, "game").is_none(), "the deal is over");

    event(&mut world, wilbert, Q663, "30846-15.html");
    assert_eq!(item_count(&world, PLAYER, 8766), 0, "two buy-ins paid");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("1"));
    world.force_rolls([9]); // the sun 5
    event(&mut world, wilbert, Q663, "30846-16.html");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("2"));

    let before = item_count(&world, PLAYER, ADENA);
    event(&mut world, wilbert, Q663, "30846-20.html");
    assert_eq!(item_count(&world, PLAYER, ADENA) - before, 80_000);
    assert!(q663_var(&world, "winCount").is_none());
}

/// 146: the chooser names The Zero Hour by Java's NpcString block 640, where
/// a quest is otherwise named by its own number (109 beside it). Kahman lists
/// 146, too hard for a level 20 ("01"), and the finished 109 ("03").
#[test]
fn q146_names_itself_by_block_640() {
    let (mut world, mut rx) = dist_world(20);
    complete(&mut world, "Q00109_InSearchOfTheNest");
    let kahman = npc_here(&mut world, 31554);
    drain(&mut rx);
    handle_request_bypass_to_server(&mut world, 1, &bypass_body(&format!("npc_{kahman}_Script")));
    let page = any_html(&mut rx);
    assert!(
        page.contains("Script Q00146_TheZeroHour\"><fstring>64001</fstring>"),
        "{page}"
    );
    assert!(
        page.contains("Script Q00109_InSearchOfTheNest\"><fstring>10903</fstring>"),
        "{page}"
    );
}

/// 129: the supporter answers a finished quest with his first page, as in
/// Java; the port answered "no quest".
#[test]
fn q129_supporter_answers_a_finished_quest() {
    let (mut world, mut rx) = dist_world(65);
    complete(&mut world, Q129);
    let supporter = npc_here(&mut world, 32501);
    drain(&mut rx);
    talk(&mut world, supporter, Q129);
    assert!(any_html(&mut rx).contains("occupied Devil's Isle"));
}

/// 144: every talk NPC answers a finished quest with the shaman's page, and
/// a spent officer's buff button shows nothing.
#[test]
fn q144_finished_page_and_spent_officer() {
    let (mut world, mut rx) = dist_world(75);
    complete(&mut world, Q144);
    let supporter = npc_here(&mut world, 32502);
    drain(&mut rx);
    talk(&mut world, supporter, Q144);
    assert!(any_html(&mut rx).contains("I no longer sense the dark energy"));

    give_quest(&mut world, PLAYER, Q144, "3");
    let officer = npc_here(&mut world, 32509);
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&officer)
        .unwrap()
        .script_value = 1;
    drain(&mut rx);
    event(&mut world, officer, Q144, "buff 0");
    assert!(served_any_html(&mut rx).is_none(), "no page once spent");
}

/// 645: the bead is counted only within the party range of the monster,
/// solo as well.
#[test]
fn q645_kill_far_from_the_monster_does_not_count() {
    let (mut world, _rx) = dist_world(80);
    give_quest(&mut world, PLAYER, Q645, "1");
    let far =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 22703, SPOT.0 + 4000, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    world.force_rolls([0]);
    crate::game_loop::quests::notify_kill(&mut world, PLAYER, far, 22703, false);
    world.clear_forced_rolls();
    assert_eq!(item_count(&world, PLAYER, 46434), 0);

    let near = npc_here(&mut world, 22703);
    world.force_rolls([0]);
    crate::game_loop::quests::notify_kill(&mut world, PLAYER, near, 22703, false);
    world.clear_forced_rolls();
    assert_eq!(item_count(&world, PLAYER, 46434), 1);
}

/// 902: the boss's mark reaches a player within the party range on the
/// map, whatever the height (Java leaves z out).
#[test]
fn q902_range_leaves_the_height_out() {
    let (mut world, _rx) = dist_world(80);
    give_quest(&mut world, PLAYER, Q902, "2");
    let hero = game_loop::npc::spawn::spawn_npc_at(
        &mut world,
        25309,
        SPOT.0 + 50,
        SPOT.1,
        SPOT.2 + 3000,
        0,
    )
    .expect("spawned");
    crate::game_loop::quests::notify_kill(&mut world, PLAYER, hero, 25309, false);
    assert_eq!(item_count(&world, PLAYER, 21997), 1, "Shattered Bones");
    assert_eq!(quest_cond(&world, PLAYER, Q902), Some(5));
}

/// 905: the pay buttons want level 85, as every button does in Java.
#[test]
fn q905_pay_wants_level_85() {
    let (mut world, _rx) = dist_world(84);
    give_quest(&mut world, PLAYER, Q905, "2");
    let soul = npc_here(&mut world, 32864);
    event(&mut world, soul, Q905, "32864-11.html");
    assert_eq!(item_count(&world, PLAYER, 21903), 0);

    set_level(&mut world, PLAYER, 85);
    event(&mut world, soul, Q905, "32864-11.html");
    assert_eq!(item_count(&world, PLAYER, 21903), 1);
}

/// 10504: Theodric's briefing pages want the level and the portal stone.
#[test]
fn q10504_briefing_wants_the_stone() {
    let (mut world, mut rx) = dist_world(85);
    let theodric = npc_here(&mut world, 30755);
    // The first talk, stone in the bag, gives the quest its state.
    give_item(&mut world, PLAYER, 990_504, 3865, 1);
    talk(&mut world, theodric, Q10504);
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .remove_item(3865, 1);
    drain(&mut rx);
    event(&mut world, theodric, Q10504, "30755-05.htm");
    assert!(served_any_html(&mut rx).is_none(), "no stone, no briefing");

    give_item(&mut world, PLAYER, 990_505, 3865, 1);
    event(&mut world, theodric, Q10504, "30755-05.htm");
    assert!(any_html(&mut rx).contains("Clear Crystal"));
}
