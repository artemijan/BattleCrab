//! Levels 70–75 at the Wall of Argos: Kekropus's letters (10414 fighters,
//! 10415 mages), the Eye of Argos and Daimon (10416, 10417), and the Ertheia
//! line (10795–10797).

use super::forsaken_plains_tests::stand_at;
use super::swamp_and_forest_tests::letter;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10414: &str = "Q10414_KekropusLetterWithCourage";
const Q10415: &str = "Q10415_KekropusLetterWithWisdom";
const Q10416: &str = "Q10416_InSearchOfTheEyeOfArgos";
const Q10417: &str = "Q10417_DaimonTheWhiteEyed";
const Q10795: &str = "Q10795_LettersFromTheQueenWallOfAgros";
const Q10796: &str = "Q10796_TheEyeThatDefiedTheGods";
const Q10797: &str = "Q10797_CrossingFate";

const ANDREI: i32 = 31292;
const JANITT: i32 = 33851;
const GREGORY: i32 = 31279;
const HERMIT: i32 = 31616;
const EYE_OF_ARGOS: i32 = 31683;
const DAIMON: i32 = 27499;
const CANYON_ANTELOPE: i32 = 21294;

fn sp(world: &World) -> i64 {
    world.objects.get_component::<Player>(&PLAYER).unwrap().sp
}

/// Kekropus's letter for one class and not the other, from Andrei to Janitt.
fn kekropus_letter(world: &mut World, class: i32, (id, quest): (i32, &str), other: (i32, &str)) {
    set_level_race_class(world, PLAYER, 70, 0, class);
    letter(world, other.0);
    assert_eq!(
        quest_cond(world, PLAYER, other.1),
        None,
        "the other class's letter"
    );
    letter(world, id);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2));
    let andrei = npc_here(world, ANDREI);
    stand_at(world, andrei);
    let janitt = npc_here(world, JANITT);
    event(world, andrei, quest, "31292-03.html");
    assert_eq!(quest_cond(world, PLAYER, quest), Some(3));
    event(world, janitt, quest, "33851-02.html");
    assert!(quest_completed(world, PLAYER, quest));
}

#[test]
fn q10415_kekropus_letter_with_wisdom_is_for_mages() {
    let (mut world, _rx) = ti_world(70);
    kekropus_letter(&mut world, 94, (10415, Q10415), (10414, Q10414));
}

/// 10414 → 10416 → 10417. F195: a level 70 player is paid 10417's exp.
#[test]
fn q10414_to_q10417_the_eye_of_argos() {
    let (mut world, _rx) = ti_world(70);
    kekropus_letter(&mut world, 88, (10414, Q10414), (10415, Q10415));
    let janitt = npc_here(&mut world, JANITT);
    let eye = npc_here(&mut world, EYE_OF_ARGOS);

    set_level(&mut world, PLAYER, 70);
    talk(&mut world, janitt, Q10416);
    event(&mut world, janitt, Q10416, "33851-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10416), Some(1));
    for _ in 0..200 {
        kill(&mut world, CANYON_ANTELOPE);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10416), Some(2));
    event(&mut world, eye, Q10416, "31683-02.html");
    assert!(quest_completed(&world, PLAYER, Q10416));

    set_level(&mut world, PLAYER, 70);
    talk(&mut world, eye, Q10417);
    event(&mut world, eye, Q10417, "31683-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10417), Some(1));
    kill(&mut world, DAIMON);
    assert_eq!(quest_cond(&world, PLAYER, Q10417), Some(2));
    event(&mut world, janitt, Q10417, "31683-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10417),
        Some(2),
        "no pay before the Eye's message"
    );
    event(&mut world, eye, Q10417, "31683-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10417), Some(3));
    set_level(&mut world, PLAYER, 70);
    let before = sp(&world);
    event(&mut world, janitt, Q10417, "31683-03.html");
    assert!(quest_completed(&world, PLAYER, Q10417));
    assert!(sp(&world) > before, "F195: level 70 is paid");
}

/// 10795 → 10796 → 10797: Daimon counts only after the hundred beasts.
#[test]
fn q10795_to_q10797_the_ertheia_at_the_wall_of_argos() {
    let (mut world, _rx) = ti_world(70);
    set_level_race_class(&mut world, PLAYER, 70, 6, 185);
    letter(&mut world, 10795);
    assert_eq!(quest_cond(&world, PLAYER, Q10795), Some(2));
    let gregory = npc_here(&mut world, GREGORY);
    stand_at(&mut world, gregory);
    let hermit = npc_here(&mut world, HERMIT);
    let eye = npc_here(&mut world, EYE_OF_ARGOS);
    event(&mut world, gregory, Q10795, "31279-03.html");
    event(&mut world, hermit, Q10795, "31616-03.html");
    assert!(quest_completed(&world, PLAYER, Q10795));

    set_level(&mut world, PLAYER, 70);
    talk(&mut world, hermit, Q10796);
    event(&mut world, hermit, Q10796, "31616-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10796), Some(1));
    for _ in 0..200 {
        kill(&mut world, CANYON_ANTELOPE);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10796), Some(2));
    event(&mut world, eye, Q10796, "31683-02.html");
    assert!(quest_completed(&world, PLAYER, Q10796));

    set_level(&mut world, PLAYER, 70);
    talk(&mut world, eye, Q10797);
    event(&mut world, eye, Q10797, "31683-04.htm");
    kill(&mut world, DAIMON);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10797),
        Some(1),
        "Daimon waits for the beasts"
    );
    for _ in 0..100 {
        kill(&mut world, CANYON_ANTELOPE);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10797), Some(2));
    kill(&mut world, DAIMON);
    assert_eq!(quest_cond(&world, PLAYER, Q10797), Some(3));
    event(&mut world, eye, Q10797, "31683-07.html");
    assert!(quest_completed(&world, PLAYER, Q10797));
}
