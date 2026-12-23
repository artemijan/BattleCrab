//! Round 6 parity (quests below 10000, the top start levels): the tests of
//! the fixes in `docs/salvation/parity-audit-2026-12-23-round6-quests-c.md`,
//! on the real templates and htmls.

use super::super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::super::tauti_tests::give_quest;
use super::*;

/// Round 6: at cond 2 Kaysia offers 817's reward page only to a holder of
/// the powder, as Java's `onTalk` does; without it she has the no-quest page.
#[test]
fn kaysia_wants_the_powder_for_the_reward_page() {
    const RESEARCH: &str = "Q00817_BlackAteliaResearch";
    let (mut world, mut rx) = ti_world(101);
    give_quest(&mut world, PLAYER, RESEARCH, "2");
    let kaysia = npc_here(&mut world, 34_051);
    drain(&mut rx);
    talk(&mut world, kaysia, RESEARCH);
    let page = any_html(&mut rx);
    assert!(!page.contains("34051-07.html"), "{page}");

    give_item(&mut world, PLAYER, 990_817, 46_145, 1);
    talk(&mut world, kaysia, RESEARCH);
    let page = any_html(&mut rx);
    assert!(page.contains("34051-07.html"), "{page}");
}

/// Round 6: Krenaht pays 843 below level 100, as Java does (no level check
/// on his reward replies); the port had answered nothing.
#[test]
fn krenaht_pays_the_marred_giants_below_level_100() {
    const CONTROL: &str = "Q00843_GiantEvolutionControl";
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, CONTROL, "4");
    let krenaht = npc_here(&mut world, 34_237);
    world.force_rolls([0]);
    menu(&mut world, PLAYER, krenaht, 843, 3101);
    assert!(quest_completed(&world, PLAYER, CONTROL));
    assert_eq!(item_count(&world, PLAYER, 47_184), 1, "the basic box");
}

/// Round 6: after the hundredth trace closes 928 for good, Lias answers with
/// Java's "already completed" page, not the daily-reset notice; a day's
/// mission still gets the daily notice.
#[test]
fn lias_after_the_hundredth_trace() {
    const SUBJUGATION: &str = "Q00928_100DaySubjugationOperation";
    const TRACES: i32 = 47_511;
    for (held, page_says) in [(0, "daily quest"), (99, "already completed")] {
        let (mut world, mut rx) = ti_world(100);
        give_quest(&mut world, PLAYER, SUBJUGATION, "2");
        if held > 0 {
            give_item(&mut world, PLAYER, 990_928, TRACES, held);
        }
        let lias = npc_here(&mut world, 34_265);
        event(&mut world, lias, SUBJUGATION, "34265-07.html");
        assert!(quest_completed(&world, PLAYER, SUBJUGATION));
        assert_eq!(item_count(&world, PLAYER, TRACES), held + 1);
        drain(&mut rx);
        talk(&mut world, lias, SUBJUGATION);
        let page = any_html(&mut rx);
        assert!(page.contains(page_says), "{held}: {page}");
    }
}

/// Round 6: Leona's most common prize for 775 is the Blackbird Clan Basic
/// Supply Box. Java gave a Chaos Fragment there, a quest item the quest's
/// exit took straight back, so most missions paid no box.
#[test]
fn leona_pays_the_basic_box_not_a_fragment() {
    const CHAOS: &str = "Q00775_RetrievingTheChaosFragment";
    const FRAGMENT: i32 = 37_766;
    let (mut world, _rx) = ti_world(99);
    give_quest(&mut world, PLAYER, CHAOS, "5");
    give_item(&mut world, PLAYER, 990_775, FRAGMENT, 250);
    let leona = npc_here(&mut world, 31_595);
    world.force_rolls([50]);
    event(&mut world, leona, CHAOS, "31595-10.html");
    assert!(quest_completed(&world, PLAYER, CHAOS));
    assert_eq!(item_count(&world, PLAYER, 47_172), 1, "the basic box");
    assert_eq!(item_count(&world, PLAYER, FRAGMENT), 0);
}

/// Round 6: Nerupa pays 675's largest mission with Java's 7,486,978 adena,
/// not three times the smallest sum (7,486,977).
#[test]
fn nerupa_pays_the_largest_petal_mission_javas_sum() {
    const A_THREAD: &str = "Q00675_WhatTheThreadOfThePastShows";
    let (mut world, _rx) = ti_world(103);
    world.cfg.rates.rate_quest_reward_adena = 1.0;
    give_quest(&mut world, PLAYER, A_THREAD, "7");
    let nerupa = npc_here(&mut world, 34_412);
    world.force_rolls([50]);
    event(&mut world, nerupa, A_THREAD, "34412-10.html");
    assert!(quest_completed(&world, PLAYER, A_THREAD));
    assert_eq!(item_count(&world, PLAYER, 57), 7_486_978);
    assert_eq!(item_count(&world, PLAYER, 48_399), 1, "the advanced box");
}

/// Round 6: Irene pays 841 whatever the level, as Java does; the port had
/// added a level gate that made her answer nothing.
#[test]
fn irene_pays_the_nymph_mission_below_level_102() {
    const A_CONTAINMENT: &str = "Q00841_ContaminationContainment";
    let (mut world, _rx) = ti_world(101);
    give_quest(&mut world, PLAYER, A_CONTAINMENT, "5");
    let irene = npc_here(&mut world, 34_233);
    world.force_rolls([0]);
    menu(&mut world, PLAYER, irene, 841, 3101);
    assert!(quest_completed(&world, PLAYER, A_CONTAINMENT));
    assert_eq!(item_count(&world, PLAYER, 47_178), 1, "the basic box");
}

/// 827–831: the quest's report NPCs in the field, with the first line of the
/// report page and of the start NPC's day's-done page.
const B_GLUDIN_DAILIES: [(&str, i32, &str, &str); 5] = [
    (
        "Q00827_EinhasadsOrder",
        34_151,
        "Did you succeed?",
        "Their ambitions will never",
    ),
    (
        "Q00828_EvasBlessing",
        34_152,
        "you saved many of the captives",
        "Come back later.",
    ),
    (
        "Q00829_MaphrsSalvation",
        34_153,
        "Did you find the box?",
        "I have not a mission for you today",
    ),
    (
        "Q00830_TheWayOfTheGiantsPawn",
        34_154,
        "Did you succeed?",
        "Their ambitions will never",
    ),
    (
        "Q00831_SayhasScheme",
        34_155,
        "You're done! Any injuries?",
        "I was born and raised in Aden",
    ),
];

/// Round 6: in 827–831 the field NPC asks for the report at any step, as
/// Java's does (its button still pays at cond 2 only), and answers a quest
/// done for the day with the day's-done page, not the no-quest page.
#[test]
fn gludin_dailies_field_npc_answers_every_step() {
    for (quest, field_id, report, done) in B_GLUDIN_DAILIES {
        let (mut world, mut rx) = ti_world(100);
        give_quest(&mut world, PLAYER, quest, "1");
        let field = npc_here(&mut world, field_id);
        drain(&mut rx);
        talk(&mut world, field, quest);
        let page = any_html(&mut rx);
        assert!(page.contains(report), "{quest} at cond 1: {page}");

        event(&mut world, field, quest, &format!("{field_id}-02.html"));
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(1),
            "{quest}: no pay at cond 1"
        );

        world
            .objects
            .get_component_mut::<crate::model::components::social::Quests>(&PLAYER)
            .unwrap()
            .0
            .get_mut(quest)
            .unwrap()
            .state = crate::model::quest::state::COMPLETED;
        drain(&mut rx);
        talk(&mut world, field, quest);
        let page = any_html(&mut rx);
        assert!(page.contains(done), "{quest} done for the day: {page}");
    }
}

/// Round 6: 846's pay buttons pay at their cond alone, as Java's do. The
/// port also asked for level 101, so a player who had lost a level got
/// nothing and no page.
#[test]
fn building_up_strength_pays_without_a_level_check() {
    const Q: &str = "Q00846_BuildingUpStrength";
    let (mut world, _rx) = ti_world(100);
    give_quest(&mut world, PLAYER, Q, "5");
    let dinford = npc_here(&mut world, 34_236);
    menu(&mut world, PLAYER, dinford, 846, 3101);
    assert!(quest_completed(&world, PLAYER, Q));
    assert_eq!(
        item_count(&world, PLAYER, 47_175),
        1,
        "the basic supply box"
    );
}
