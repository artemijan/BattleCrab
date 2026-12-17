//! Level 65 in the Swamp of Screams (fighters: 10408–10410; Ertheia:
//! 10789–10791) and the Forest of the Dead (mages: 10411–10413; Ertheia:
//! 10792–10794).

use super::forsaken_plains_tests::{first_of, stand_at};
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10408: &str = "Q10408_KekropusLetterTheSwampOfScreams";
const Q10409: &str = "Q10409_ASuspiciousVagabondInTheSwamp";
const Q10410: &str = "Q10410_EmbryoInTheSwampOfScreams";
const Q10411: &str = "Q10411_KekropusLetterTheForestOfTheDead";
const Q10412: &str = "Q10412_ASuspiciousVagabondInTheForest";
const Q10413: &str = "Q10413_EmbryoInTheForestOfTheDead";

const Q10789: &str = "Q10789_LettersFromTheQueenSwampOfScreams";
const Q10790: &str = "Q10790_AMercenaryHelper";
const Q10791: &str = "Q10791_TheManOfMystery";
const Q10792: &str = "Q10792_LettersFromTheQueenForestOfTheDead";
const Q10793: &str = "Q10793_SaveTheSouls";
const Q10794: &str = "Q10794_InvestigateTheForest";

const MATHIAS: i32 = 31340;
const INNOCENTIN: i32 = 31328;
const DOKARA: i32 = 33847;
const HATUBA: i32 = 33849;
const ERTHEIA: i32 = 6;
const MARAUDER: i32 = 184;
const CLOUD_BREAKER: i32 = 185;
/// Human Gladiator and Human Archmage.
const FIGHTER: i32 = 88;
const MAGE: i32 = 94;

pub(super) fn letter(world: &mut World, id: i32) {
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

/// Navari's letter for one Ertheia class, not the other's, from Innocentin
/// to the tracker.
fn queen_letter(
    world: &mut World,
    class: i32,
    (id, quest): (i32, &str),
    other: (i32, &str),
    tracker: i32,
) -> i32 {
    set_level_race_class(world, PLAYER, 65, ERTHEIA, class);
    letter(world, other.0);
    assert_eq!(
        quest_cond(world, PLAYER, other.1),
        None,
        "the other class's letter"
    );
    letter(world, id);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2));
    let innocentin = npc_here(world, INNOCENTIN);
    stand_at(world, innocentin);
    let tracker_oid = npc_here(world, tracker);
    event(world, innocentin, quest, "31328-03.html");
    assert_eq!(quest_cond(world, PLAYER, quest), Some(3));
    event(world, tracker_oid, quest, &format!("{tracker}-03.html"));
    assert!(quest_completed(world, PLAYER, quest));
    set_level(world, PLAYER, 65);
    tracker_oid
}

/// 10789 → 10790 → 10791. F194: a cocoon broken after the captain fell
/// neither sets the quest back nor calls another captain; "thank" removes
/// only Kain.
#[test]
fn q10789_to_q10791_the_marauder_in_the_swamp() {
    let (mut world, _rx) = ti_world(65);
    let dokara = queen_letter(
        &mut world,
        MARAUDER,
        (10789, Q10789),
        (10792, Q10792),
        DOKARA,
    );

    talk(&mut world, dokara, Q10790);
    event(&mut world, dokara, Q10790, "33847-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10790), Some(1));
    event(&mut world, dokara, Q10790, "33847-07.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10790),
        Some(1),
        "no pay before the kills"
    );
    for _ in 0..300 {
        kill(&mut world, 21519);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10790), Some(2));
    event(&mut world, dokara, Q10790, "33847-07.html");
    assert!(quest_completed(&world, PLAYER, Q10790));

    set_level(&mut world, PLAYER, 65);
    talk(&mut world, dokara, Q10791);
    event(&mut world, dokara, Q10791, "33847-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10791), Some(1));
    for _ in 0..4 {
        kill(&mut world, 27536);
    }
    assert!(first_of(&world, 27542).is_none());
    kill(&mut world, 27537);
    assert_eq!(quest_cond(&world, PLAYER, Q10791), Some(2));
    let captain = first_of(&world, 27542).expect("the fifth cocoon calls the captain");
    assert!(hate_on(&world, captain, PLAYER) >= 999.0);
    let kain = first_of(&world, 33993).expect("Kain comes to help");

    crate::game_loop::quests::dispatch::notify_attack(
        &mut world, PLAYER, captain, 27542, None, false,
    );
    crate::game_loop::quests::dispatch::notify_attack(
        &mut world, PLAYER, captain, 27542, None, false,
    );
    assert_eq!(
        world.npcs_by_id.get(&27543).map_or(0, Vec::len),
        5,
        "five stakatos, once"
    );

    game_loop::npc::npc_do_die(&mut world, captain, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10791), Some(3));
    kill(&mut world, 27538);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10791),
        Some(3),
        "F194: no step back"
    );
    assert_eq!(
        world.npcs_by_id.get(&27542).map_or(0, |v| v
            .iter()
            .filter(|&&o| !game_loop::helpers::is_dead(&world, o))
            .count()),
        0,
        "F194: no second captain"
    );

    event(&mut world, dokara, Q10791, "thank");
    assert!(
        first_of(&world, DOKARA).is_some(),
        "F194: thank leaves Dokara be"
    );
    event(&mut world, kain, Q10791, "thank");
    assert!(first_of(&world, 33993).is_none(), "Kain leaves");

    event(&mut world, dokara, Q10791, "33847-07.html");
    assert!(quest_completed(&world, PLAYER, Q10791));
}

/// 10792 → 10793 → 10794. F194: the Tombstone gives the box only after the
/// hundred kills, and only itself.
#[test]
fn q10792_to_q10794_the_cloud_breaker_in_the_forest() {
    let (mut world, _rx) = ti_world(65);
    let hatuba = queen_letter(
        &mut world,
        CLOUD_BREAKER,
        (10792, Q10792),
        (10789, Q10789),
        HATUBA,
    );

    talk(&mut world, hatuba, Q10793);
    event(&mut world, hatuba, Q10793, "33849-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10793), Some(1));
    for _ in 0..200 {
        kill(&mut world, 21547);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10793), Some(2));
    event(&mut world, hatuba, Q10793, "33849-08.html");
    assert!(quest_completed(&world, PLAYER, Q10793));

    set_level(&mut world, PLAYER, 65);
    talk(&mut world, hatuba, Q10794);
    event(&mut world, hatuba, Q10794, "33849-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10794), Some(1));
    let tombstone = npc_here(&mut world, 31531);
    event(&mut world, tombstone, Q10794, "31531-02.html");
    assert_eq!(
        item_count(&world, PLAYER, 39725),
        0,
        "F194: no box before the kills"
    );
    for _ in 0..100 {
        kill(&mut world, 21596);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10794), Some(1));
    event(&mut world, hatuba, Q10794, "31531-02.html");
    assert_eq!(
        item_count(&world, PLAYER, 39725),
        0,
        "F194: only at the Tombstone"
    );
    event(&mut world, tombstone, Q10794, "31531-02.html");
    assert_eq!(item_count(&world, PLAYER, 39725), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10794), Some(4));
    event(&mut world, hatuba, Q10794, "33849-08.html");
    assert!(quest_completed(&world, PLAYER, Q10794));
    assert_eq!(item_count(&world, PLAYER, 39725), 0);
}
