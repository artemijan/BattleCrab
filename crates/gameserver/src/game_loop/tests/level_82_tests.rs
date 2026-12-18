//! Level 82: the Beast Farm (19, 20, 631) and Winds of Change with its
//! two sequels (237–239).

use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const TUNATUN: i32 = 31537;
const Q19: &str = "Q00019_GoToThePastureland";

/// Vladimir's veal to Tunatun. F176: the start button does nothing below
/// 82. F205: Tunatun pays only a player on the quest.
#[test]
fn q19_go_to_the_pastureland() {
    let (mut world, _rx) = ti_world(81);
    let vladimir = npc_here(&mut world, 31302);
    let tunatun = npc_here(&mut world, TUNATUN);
    created(&mut world, Q19);
    event(&mut world, vladimir, Q19, "31302-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q19), Some(0), "F176: 82 first");
    give_item(&mut world, PLAYER, 9_000_001, 15532, 1);
    event(&mut world, tunatun, Q19, "31537-02.htm");
    assert_eq!(item_count(&world, PLAYER, 57), 0, "F205: not on the quest");

    set_level(&mut world, PLAYER, 82);
    talk(&mut world, vladimir, Q19);
    event(&mut world, vladimir, Q19, "31302-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q19), Some(1));
    let adena = item_count(&world, PLAYER, 57);
    talk(&mut world, tunatun, Q19);
    event(&mut world, tunatun, Q19, "31537-02.htm");
    assert!(quest_completed(&world, PLAYER, Q19));
    assert_eq!(item_count(&world, PLAYER, 57), adena + 299928);
    assert_eq!(item_count(&world, PLAYER, 15532), 0);
}

const Q20: &str = "Q00020_BringUpWithLove";

/// Tunatun trades the Jewel of Innocence for a Water Crystal (the jewel
/// itself comes from taming: `area_scripts_tests`).
#[test]
fn q20_bring_up_with_love() {
    let (mut world, _rx) = ti_world(81);
    let tunatun = npc_here(&mut world, TUNATUN);
    created(&mut world, Q20);
    event(&mut world, tunatun, Q20, "31537-11.html");
    assert_eq!(quest_cond(&world, PLAYER, Q20), Some(0), "F176: 82 first");
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, tunatun, Q20);
    event(&mut world, tunatun, Q20, "31537-11.html");
    assert_eq!(quest_cond(&world, PLAYER, Q20), Some(1));
    give_item(&mut world, PLAYER, 9_000_001, 15533, 1);
    event(&mut world, tunatun, Q20, "31537-16.html");
    assert!(!quest_completed(&world, PLAYER, Q20), "cond 2 first");
    world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(Q20)
        .unwrap()
        .vars
        .insert("cond".into(), "2".into());
    event(&mut world, tunatun, Q20, "31537-16.html");
    assert!(quest_completed(&world, PLAYER, Q20));
    assert_eq!(item_count(&world, PLAYER, 9553), 1);
    assert_eq!(item_count(&world, PLAYER, 15533), 0);
}

const Q631: &str = "Q00631_DeliciousTopChoiceMeat";

/// 120 Prime Meat buy one of Tunatun's prizes, again and again. F176: the
/// accept button does not restart a quest under way.
#[test]
fn q631_delicious_top_choice_meat() {
    let (mut world, _rx) = ti_world(82);
    let tunatun = npc_here(&mut world, TUNATUN);
    talk(&mut world, tunatun, Q631);
    event(&mut world, tunatun, Q631, "quest_accept");
    assert_eq!(quest_cond(&world, PLAYER, Q631), Some(1));
    super::level_80_tests::kill_until(&mut world, Q631, 18893, 1);
    assert_eq!(item_count(&world, PLAYER, 15534), 120);
    event(&mut world, tunatun, Q631, "quest_accept");
    assert_eq!(quest_cond(&world, PLAYER, Q631), Some(2), "F176");
    world.force_rolls([6]); // two Golden Spice Crates
    event(&mut world, tunatun, Q631, "31537-06.html");
    assert_eq!(item_count(&world, PLAYER, 15534), 0);
    assert_eq!(item_count(&world, PLAYER, 15482), 1);
    assert_eq!(
        quest_cond(&world, PLAYER, Q631),
        None,
        "over; take it again"
    );
}

const Q237: &str = "Q00237_WindsOfChange";
const Q238: &str = "Q00238_SuccessFailureOfBusiness";
const Q239: &str = "Q00239_WontYouJoinUs";
const HELVETICA: i32 = 32641;
const ATHENIA: i32 = 32643;

/// Flauen to Iason, Roman and Morelyn, then Iason's letter to Helvetica or
/// Athenia, whose rewards open 238 or 239 (and close the other).
fn winds_of_change(world: &mut World, letter: &str) {
    let flauen = npc_here(world, 30899);
    let iason = npc_here(world, 30969);
    let roman = npc_here(world, 30897);
    let morelyn = npc_here(world, 30925);
    talk(world, flauen, Q237);
    event(world, flauen, Q237, "30899-06.html");
    assert_eq!(item_count(world, PLAYER, 14862), 1);
    talk(world, iason, Q237);
    event(world, iason, Q237, "30969-02.html");
    event(world, iason, Q237, "30969-05.html");
    talk(world, roman, Q237);
    event(world, roman, Q237, "30897-03.html");
    talk(world, morelyn, Q237);
    event(world, morelyn, Q237, "30925-03.html");
    assert_eq!(quest_cond(world, PLAYER, Q237), Some(4));
    talk(world, iason, Q237);
    event(world, iason, Q237, letter);
}

/// F205: Helvetica's and Athenia's reward buttons pay only the player
/// carrying their letter, once.
#[test]
fn q237_winds_of_change() {
    let (mut world, _rx) = ti_world(82);
    let helvetica = npc_here(&mut world, HELVETICA);
    let athenia = npc_here(&mut world, ATHENIA);
    created(&mut world, Q237);
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert_eq!(item_count(&world, PLAYER, 14865), 0, "F205: not before");
    winds_of_change(&mut world, "30969-10.html");
    assert_eq!(quest_cond(&world, PLAYER, Q237), Some(6));
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert_eq!(
        item_count(&world, PLAYER, 14865),
        0,
        "F205: Athenia's letter"
    );
    talk(&mut world, athenia, Q237);
    event(&mut world, athenia, Q237, "32643-02.html");
    assert!(quest_completed(&world, PLAYER, Q237));
    assert_eq!(item_count(&world, PLAYER, 14866), 1);
    event(&mut world, athenia, Q237, "32643-02.html");
    assert_eq!(item_count(&world, PLAYER, 14866), 1, "F205: once");
}

/// 238: ten pieces from the braziers, then twenty fragments; 239 is shut.
/// F205: the pieces go at the button, so a closed page does not strand the
/// player.
#[test]
fn q238_success_failure_of_business() {
    let (mut world, _rx) = ti_world(82);
    let helvetica = npc_here(&mut world, HELVETICA);
    let athenia = npc_here(&mut world, ATHENIA);
    winds_of_change(&mut world, "30969-09.html");
    talk(&mut world, helvetica, Q237);
    event(&mut world, helvetica, Q237, "32641-02.html");
    assert!(quest_completed(&world, PLAYER, Q237));
    set_level(&mut world, PLAYER, 82);

    talk(&mut world, helvetica, Q238);
    event(&mut world, helvetica, Q238, "32641-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(1));
    for _ in 0..10 {
        kill(&mut world, 18806);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(2));
    talk(&mut world, helvetica, Q238);
    talk(&mut world, helvetica, Q238);
    assert_eq!(item_count(&world, PLAYER, 14867), 10, "F205: still held");
    event(&mut world, helvetica, Q238, "32641-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q238), Some(3));
    assert_eq!(item_count(&world, PLAYER, 14867), 0);
    super::level_80_tests::kill_until(&mut world, Q238, 22659, 3);
    talk(&mut world, helvetica, Q238);
    assert!(quest_completed(&world, PLAYER, Q238));
    assert_eq!(
        item_count(&world, PLAYER, 14865),
        0,
        "the Vicinity is spent"
    );

    set_level(&mut world, PLAYER, 82);
    created(&mut world, Q239);
    event(&mut world, athenia, Q239, "32643-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q239),
        Some(0),
        "F176: 238 shuts 239"
    );
}

/// 239 the same at Athenia, from her certificate.
#[test]
fn q239_wont_you_join_us() {
    let (mut world, _rx) = ti_world(82);
    let athenia = npc_here(&mut world, ATHENIA);
    winds_of_change(&mut world, "30969-10.html");
    talk(&mut world, athenia, Q237);
    event(&mut world, athenia, Q237, "32643-02.html");
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, athenia, Q239);
    event(&mut world, athenia, Q239, "32643-03.html");
    for _ in 0..10 {
        kill(&mut world, 18805);
    }
    talk(&mut world, athenia, Q239);
    event(&mut world, athenia, Q239, "32643-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q239), Some(3));
    super::level_80_tests::kill_until(&mut world, Q239, 22656, 3);
    talk(&mut world, athenia, Q239);
    assert!(quest_completed(&world, PLAYER, Q239));
    assert_eq!(item_count(&world, PLAYER, 14866), 0);
}
