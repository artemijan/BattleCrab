//! Levels 56–61 in the Forsaken Plains: Kekropus's and Navari's letters
//! (10401, 10782), Eblune's and Novian's quests after them (10402, 10403,
//! 10709; 10783, 10784) and Paterson's repeatable hunt (747).

use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::*;

const Q747: &str = "Q00747_DefendingTheForsakenPlains";
const Q10401: &str = "Q10401_KekropusLetterDecodingTheBadge";
const Q10402: &str = "Q10402_NowhereToTurn";
const Q10403: &str = "Q10403_TheGuardianGiant";
const Q10709: &str = "Q10709_TheStolenSeed";
const Q10782: &str = "Q10782_LettersFromTheQueenForsakenPlains";
const Q10783: &str = "Q10783_TracesOfAnAmbush";
const Q10784: &str = "Q10784_TheBrokenDevice";

const PATERSON: i32 = 33864;
const EBLUNE: i32 = 33865;
const NOVIAN: i32 = 33866;
const ORVEN: i32 = 30857;
const CONTROL_DEVICE: i32 = 33961;
const AKUM: i32 = 27504;
const CURSED_AKUM: i32 = 27520;
const EMBRYO_PREDATOR: i32 = 27539;

pub(super) fn stand_at(world: &mut World, npc: i32) {
    let (x, y, z) = crate::game_loop::space::position::pos_of(world, npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (x, y, z);
}

pub(super) fn first_of(world: &World, id: i32) -> Option<i32> {
    world.npcs_by_id.get(&id).and_then(|v| v.first().copied())
}

/// Kekropus's letter to Eblune, a hundred kills, the Guardian Giant (who
/// goes for the player) and the stolen seed. F178: the device's button does
/// nothing at Novian.
#[test]
fn q10401_to_q10709_the_guardian_giant() {
    let (mut world, mut rx) = ti_world(56);
    drain(&mut rx);
    crate::game_loop::quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10401);
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        &mut world,
        1,
        "Q10401_teleport",
        true,
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10401), Some(2));
    let paterson = npc_here(&mut world, PATERSON);
    stand_at(&mut world, paterson);
    let eblune = npc_here(&mut world, EBLUNE);
    let novian = npc_here(&mut world, NOVIAN);
    event(&mut world, paterson, Q10401, "33864-03.html");
    event(&mut world, eblune, Q10401, "33865-02.html");
    assert!(quest_completed(&world, PLAYER, Q10401));

    set_level(&mut world, PLAYER, 56);
    talk(&mut world, eblune, Q10402);
    event(&mut world, eblune, Q10402, "33865-04.htm");
    for _ in 0..100 {
        kill(&mut world, 21017);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10402), Some(2));
    event(&mut world, eblune, Q10402, "33865-07.html");
    assert!(quest_completed(&world, PLAYER, Q10402));

    set_level(&mut world, PLAYER, 58);
    talk(&mut world, novian, Q10403);
    event(&mut world, novian, Q10403, "33866-04.htm");
    for _ in 0..90 {
        kill(&mut world, 20650);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10403), Some(2));
    let akum = first_of(&world, AKUM).expect("the Guardian Giant comes");
    assert!(
        hate_on(&world, akum, PLAYER) >= 999.0,
        "and goes for the player"
    );
    game_loop::npc::death::npc_do_die(&mut world, akum, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10403), Some(3));
    event(&mut world, novian, Q10403, "33866-07.html");
    assert!(quest_completed(&world, PLAYER, Q10403));

    set_level(&mut world, PLAYER, 58);
    talk(&mut world, novian, Q10709);
    event(&mut world, novian, Q10709, "33866-04.htm");
    assert_eq!(
        item_count(&world, PLAYER, 39510),
        1,
        "Akum's memory fragment"
    );
    event(&mut world, novian, Q10709, "action");
    assert_eq!(item_count(&world, PLAYER, 39510), 1, "F178: not at Novian");
    let device = npc_here(&mut world, CONTROL_DEVICE);
    event(&mut world, device, Q10709, "action");
    assert_eq!(item_count(&world, PLAYER, 39510), 0);
    advance_ticks(&mut world, 40);
    assert_eq!(quest_cond(&world, PLAYER, Q10709), Some(2));
    let cursed = first_of(&world, CURSED_AKUM).expect("Akum comes back cursed");
    game_loop::npc::death::npc_do_die(&mut world, cursed, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10709), Some(3));
    event(&mut world, novian, Q10709, "33866-07.html");
    assert!(quest_completed(&world, PLAYER, Q10709));
    assert_eq!(item_count(&world, PLAYER, 46851), 1, "Paulina's set");
}

/// The Ertheia side: Navari's letter to Novian, the embryo predators'
/// scraps and the broken device. F179: no reward right after the start.
#[test]
fn q10782_to_q10784_the_ertheia_plains() {
    let (mut world, mut rx) = ti_world(56);
    set_level_race_class(&mut world, PLAYER, 56, 6, 182);
    drain(&mut rx);
    crate::game_loop::quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10782);
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        &mut world,
        1,
        "Q10782_teleport",
        true,
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10782), Some(2));
    let orven = npc_here(&mut world, ORVEN);
    stand_at(&mut world, orven);
    let novian = npc_here(&mut world, NOVIAN);
    event(&mut world, orven, Q10782, "30857-03.html");
    event(&mut world, novian, Q10782, "33866-03.html");
    assert!(quest_completed(&world, PLAYER, Q10782));

    set_level(&mut world, PLAYER, 56);
    talk(&mut world, novian, Q10783);
    event(&mut world, novian, Q10783, "33866-05.htm");
    event(&mut world, novian, Q10783, "33866-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10783), Some(1), "F179: not yet");
    let mut killed = rustc_hash::FxHashSet::default();
    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q10783) == Some(2) {
            break;
        }
        kill(&mut world, 21017);
        let predators = world
            .npcs_by_id
            .get(&EMBRYO_PREDATOR)
            .cloned()
            .unwrap_or_default();
        for mob in predators {
            if killed.insert(mob) {
                game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
            }
        }
    }
    assert_eq!(item_count(&world, PLAYER, 39722), 50);
    event(&mut world, novian, Q10783, "33866-08.html");
    assert!(quest_completed(&world, PLAYER, Q10783));

    set_level(&mut world, PLAYER, 56);
    talk(&mut world, novian, Q10784);
    event(&mut world, novian, Q10784, "33866-05.htm");
    for _ in 0..200 {
        kill(&mut world, 20647);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10784), Some(2));
    event(&mut world, novian, Q10784, "33866-08.html");
    assert!(quest_completed(&world, PLAYER, Q10784));
}

/// Paterson's hunt: main class only, both pages shown (F172), 200 + 200
/// marks, and it repeats.
#[test]
fn q747_defending_the_forsaken_plains() {
    let (mut world, mut rx) = ti_world(56);
    let paterson = npc_here(&mut world, PATERSON);
    let eblune = npc_here(&mut world, EBLUNE);
    talk(&mut world, paterson, Q747);
    drain(&mut rx);
    event(&mut world, paterson, Q747, "petterzan_q0747_06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q747), Some(1));
    assert!(!any_html(&mut rx).is_empty(), "F172: the page is shown");
    event(&mut world, eblune, Q747, "evluena_q0747_03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q747), Some(2));
    for _ in 0..200 {
        kill(&mut world, 20679);
        kill(&mut world, 20648);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q747), Some(3));
    event(&mut world, paterson, Q747, "petterzan_q0747_10.htm");
    assert_eq!(item_count(&world, PLAYER, 46851), 1);
    assert_eq!(item_count(&world, PLAYER, 47051), 0, "marks taken");

    set_level(&mut world, PLAYER, 56);
    talk(&mut world, paterson, Q747);
    talk(&mut world, paterson, Q747);
    event(&mut world, paterson, Q747, "petterzan_q0747_06.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q747), Some(1), "again");
}
