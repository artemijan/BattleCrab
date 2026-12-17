//! Level 65 in the Swamp of Screams (fighters: 10408–10410) and the Forest
//! of the Dead (mages: 10411–10413).

use super::forsaken_plains_tests::stand_at;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10408: &str = "Q10408_KekropusLetterTheSwampOfScreams";
const Q10409: &str = "Q10409_ASuspiciousVagabondInTheSwamp";
const Q10410: &str = "Q10410_EmbryoInTheSwampOfScreams";
const Q10411: &str = "Q10411_KekropusLetterTheForestOfTheDead";
const Q10412: &str = "Q10412_ASuspiciousVagabondInTheForest";
const Q10413: &str = "Q10413_EmbryoInTheForestOfTheDead";

const MATHIAS: i32 = 31340;
/// Human Gladiator and Human Archmage.
const FIGHTER: i32 = 88;
const MAGE: i32 = 94;

fn letter(world: &mut World, id: i32) {
    crate::game_loop::quests::dispatch::notify_tutorial_mark(world, 1, PLAYER, id);
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        world,
        1,
        &format!("Q{id}_teleport"),
        true,
    );
}

/// The letter, the vagabond, and 300 embryos that rise from the kills.
fn chain(
    class: i32,
    other_letter: (i32, &str),
    quests: [&str; 3],
    giver: i32,
    vagabond: i32,
    monster: i32,
    embryo: i32,
) {
    let (mut world, _rx) = ti_world(65);
    set_level_race_class(&mut world, PLAYER, 65, 0, class);
    letter(&mut world, other_letter.0);
    assert_eq!(
        quest_cond(&world, PLAYER, other_letter.1),
        None,
        "the other class's letter"
    );
    let [letter_q, vagabond_q, embryo_q] = quests;
    let id: i32 = letter_q[1..6].parse().unwrap();
    letter(&mut world, id);
    assert_eq!(quest_cond(&world, PLAYER, letter_q), Some(2));
    let mathias = npc_here(&mut world, MATHIAS);
    stand_at(&mut world, mathias);
    let giver_oid = npc_here(&mut world, giver);
    event(&mut world, mathias, letter_q, "31340-03.html");
    event(&mut world, giver_oid, letter_q, &format!("{giver}-02.html"));
    assert!(quest_completed(&world, PLAYER, letter_q));

    set_level(&mut world, PLAYER, 65);
    talk(&mut world, giver_oid, vagabond_q);
    event(
        &mut world,
        giver_oid,
        vagabond_q,
        &format!("{giver}-04.htm"),
    );
    let vagabond_oid = npc_here(&mut world, vagabond);
    talk(&mut world, vagabond_oid, vagabond_q);
    assert_eq!(quest_cond(&world, PLAYER, vagabond_q), Some(2));
    event(
        &mut world,
        giver_oid,
        vagabond_q,
        &format!("{giver}-07.html"),
    );
    assert!(quest_completed(&world, PLAYER, vagabond_q));

    set_level(&mut world, PLAYER, 65);
    talk(&mut world, giver_oid, embryo_q);
    event(&mut world, giver_oid, embryo_q, &format!("{giver}-04.htm"));
    kill(&mut world, monster);
    let risen = world.npcs_by_id.get(&embryo).cloned().unwrap_or_default();
    assert_eq!(risen.len(), 1, "a kill calls up an embryo");
    assert!(
        hate_on(&world, risen[0], PLAYER) >= 999.0,
        "the embryo goes for the killer"
    );
    for _ in 0..300 {
        kill(&mut world, embryo);
    }
    assert_eq!(quest_cond(&world, PLAYER, embryo_q), Some(2));
    event(&mut world, giver_oid, embryo_q, &format!("{giver}-07.html"));
    assert!(quest_completed(&world, PLAYER, embryo_q));
}

#[test]
fn q10408_to_q10410_the_swamp_of_screams() {
    chain(
        FIGHTER,
        (10411, Q10411),
        [Q10408, Q10409, Q10410],
        33847,
        33848,
        21508,
        27508,
    );
}

#[test]
fn q10411_to_q10413_the_forest_of_the_dead() {
    chain(
        MAGE,
        (10408, Q10408),
        [Q10411, Q10412, Q10413],
        33849,
        33850,
        21547,
        27509,
    );
}
