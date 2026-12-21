//! Levels 46–57 in the Outlaw Forest and the Sea of Spores: the subclass
//! hunt 745, Leo's warning fires (10707), Kekropus's and Navari's letters to
//! Andy (10397, 10779) and the badge, alphabet and barrier quests after them
//! (10398, 10399, 10708; 10780, 10781).

use super::talking_island_tests::{PLAYER, complete, event, kill, npc_here, talk, ti_world};
use super::*;

const Q745: &str = "Q00745_TheOutlawsAreIncoming";
const Q10397: &str = "Q10397_KekropusLetterASuspiciousBadge";
const Q10398: &str = "Q10398_ASuspiciousBadge";
const Q10399: &str = "Q10399_TheAlphabetOfTheGiants";
const Q10707: &str = "Q10707_FlamesOfSorrow";
const Q10708: &str = "Q10708_StrengthenTheBarrier";
const Q10779: &str = "Q10779_LettersFromTheQueenSeaOfSpores";
const Q10780: &str = "Q10780_AWeakenedBarrier";
const Q10781: &str = "Q10781_IngredientsToEnforcements";

const FLUTTER: i32 = 30677;
const KELIOS: i32 = 33862;
const MOUEN: i32 = 30196;
const LEO: i32 = 33863;
const WARNING_FIRE: i32 = 19545;
const VENGEFUL_SPIRIT: i32 = 27518;
const ANDY: i32 = 33845;
const BACON: i32 = 33846;
const HOLINT: i32 = 30191;
const BARRIER_ENFORCER: i32 = 33960;

/// Puts the player next to `npc` (the letters teleport them away).
fn stand_at(world: &mut World, npc: i32) {
    let (x, y, z) = crate::game_loop::space::position::pos_of(world, npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (x, y, z);
}

fn npcs_of(world: &World, id: i32) -> usize {
    world.npcs_by_id.get(&id).map_or(0, Vec::len)
}

/// 745 needs a subclass; Kelios's button works only at the first step
/// (F177); Mouen pays for 20 + 50 + 80 drops.
#[test]
fn q745_the_outlaws_are_incoming() {
    let (mut world, _rx) = ti_world(46);
    let flutter = npc_here(&mut world, FLUTTER);
    let kelios = npc_here(&mut world, KELIOS);
    let mouen = npc_here(&mut world, MOUEN);
    talk(&mut world, flutter, Q745);
    event(
        &mut world,
        flutter,
        Q745,
        "head_blacksmith_flutter_q0745_06.htm",
    );
    assert_ne!(
        quest_cond(&world, PLAYER, Q745),
        Some(1),
        "F176: no subclass, no start"
    );

    world
        .objects
        .get_component_mut::<model::Player>(&PLAYER)
        .unwrap()
        .class_index = 1;
    talk(&mut world, flutter, Q745);
    event(
        &mut world,
        flutter,
        Q745,
        "head_blacksmith_flutter_q0745_06.htm",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q745), Some(1));
    event(&mut world, kelios, Q745, "kelios_q0745_03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q745), Some(2));
    for (mob, n) in [(20241, 20), (20573, 50), (21261, 80)] {
        for _ in 0..n {
            kill(&mut world, mob);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q745), Some(3));
    event(&mut world, kelios, Q745, "kelios_q0745_03.htm");
    assert_eq!(
        quest_cond(&world, PLAYER, Q745),
        Some(3),
        "F177: no step back"
    );
    event(&mut world, mouen, Q745, "mouen_q0745_03.htm");
    assert!(quest_completed(&world, PLAYER, Q745));
}

/// Leo's warning fire calls up a vengeful spirit; five marks. F178: the
/// fire's button does nothing at Leo.
#[test]
fn q10707_flames_of_sorrow() {
    let (mut world, _rx) = ti_world(46);
    complete(&mut world, "Q10395_NotATraitor");
    let leo = npc_here(&mut world, LEO);
    talk(&mut world, leo, Q10707);
    event(&mut world, leo, Q10707, "33863-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10707), Some(1));
    event(&mut world, leo, Q10707, "spawnMonster");
    assert_eq!(npcs_of(&world, LEO), 1, "F178: Leo stays");
    assert_eq!(npcs_of(&world, VENGEFUL_SPIRIT), 0);
    let fire = npc_here(&mut world, WARNING_FIRE);
    event(&mut world, fire, Q10707, "spawnMonster");
    assert_eq!(npcs_of(&world, VENGEFUL_SPIRIT), 1, "the spirit comes");
    for _ in 0..200 {
        if quest_cond(&world, PLAYER, Q10707) == Some(2) {
            break;
        }
        kill(&mut world, VENGEFUL_SPIRIT);
    }
    assert_eq!(item_count(&world, PLAYER, 39508), 5);
    event(&mut world, leo, Q10707, "33863-06.html");
    assert!(quest_completed(&world, PLAYER, Q10707));
}

/// Kekropus's letter to Andy, the badges, the alphabet and the barrier key.
/// F176: no start out of order; F178: the key works only at the Enforcer.
#[test]
fn q10397_to_q10708_the_giants_alphabet() {
    let (mut world, mut rx) = ti_world(52);
    drain(&mut rx);
    crate::game_loop::quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10397);
    assert_eq!(quest_cond(&world, PLAYER, Q10397), Some(1));
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        &mut world,
        1,
        "Q10397_teleport",
        true,
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10397), Some(2));
    let mouen = npc_here(&mut world, MOUEN);
    stand_at(&mut world, mouen);
    let andy = npc_here(&mut world, ANDY);
    let bacon = npc_here(&mut world, BACON);
    event(&mut world, mouen, Q10397, "30196-03.html");
    assert_eq!(
        item_count(&world, PLAYER, 37027),
        1,
        "the Sea of Spores scroll"
    );
    event(&mut world, andy, Q10397, "33845-02.html");
    assert!(quest_completed(&world, PLAYER, Q10397));

    set_level(&mut world, PLAYER, 52);
    talk(&mut world, bacon, Q10399);
    event(&mut world, bacon, Q10399, "33846-03.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q10399),
        Some(1),
        "F176: 10398 first"
    );
    talk(&mut world, andy, Q10398);
    event(&mut world, andy, Q10398, "33845-03.html");
    for _ in 0..500 {
        if quest_cond(&world, PLAYER, Q10398) == Some(2) {
            break;
        }
        kill(&mut world, 23305);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10398), Some(2));
    event(&mut world, bacon, Q10398, "33846-03.html");
    assert!(quest_completed(&world, PLAYER, Q10398));

    set_level(&mut world, PLAYER, 52);
    talk(&mut world, bacon, Q10399);
    event(&mut world, bacon, Q10399, "33846-03.htm");
    for _ in 0..50 {
        kill(&mut world, 23309);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10399), Some(2));
    event(&mut world, bacon, Q10399, "33846-06.html");
    assert!(quest_completed(&world, PLAYER, Q10399));

    set_level(&mut world, PLAYER, 52);
    talk(&mut world, bacon, Q10708);
    event(&mut world, bacon, Q10708, "33846-03.htm");
    assert_eq!(item_count(&world, PLAYER, 39509), 1, "the key");
    event(&mut world, bacon, Q10708, "activateKey");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10708),
        Some(1),
        "F178: not at Bacon"
    );
    let enforcer = npc_here(&mut world, BARRIER_ENFORCER);
    event(&mut world, enforcer, Q10708, "activateKey");
    assert_eq!(quest_cond(&world, PLAYER, Q10708), Some(2));
    assert_eq!(npcs_of(&world, 27519), 3, "three Laikels");
    assert_eq!(npcs_of(&world, 27523), 2, "two Sealbreakers");
    event(&mut world, bacon, Q10708, "33846-06.html");
    assert!(quest_completed(&world, PLAYER, Q10708));
}

/// The Ertheia side: Navari's letter to Andy, the eighty kills and the
/// eighty fragments. 10398 is not offered to Ertheia.
#[test]
fn q10779_to_q10781_the_ertheia_barrier() {
    let (mut world, mut rx) = ti_world(52);
    set_level_race_class(&mut world, PLAYER, 52, 6, 182);
    drain(&mut rx);
    crate::game_loop::quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10779);
    assert_eq!(quest_cond(&world, PLAYER, Q10779), Some(1));
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        &mut world,
        1,
        "Q10779_teleport",
        true,
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10779), Some(2));
    let holint = npc_here(&mut world, HOLINT);
    stand_at(&mut world, holint);
    let andy = npc_here(&mut world, ANDY);
    let bacon = npc_here(&mut world, BACON);
    event(&mut world, holint, Q10779, "30191-03.html");
    event(&mut world, andy, Q10779, "33845-03.html");
    assert!(quest_completed(&world, PLAYER, Q10779));

    set_level(&mut world, PLAYER, 52);
    talk(&mut world, andy, Q10398);
    event(&mut world, andy, Q10398, "33845-03.html");
    assert_ne!(
        quest_cond(&world, PLAYER, Q10398),
        Some(1),
        "not for Ertheia"
    );
    talk(&mut world, andy, Q10780);
    event(&mut world, andy, Q10780, "33845-06.htm");
    for _ in 0..79 {
        kill(&mut world, 20555);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10780), Some(1));
    kill(&mut world, 20555);
    assert_eq!(quest_cond(&world, PLAYER, Q10780), Some(2));
    event(&mut world, bacon, Q10780, "33846-03.html");
    assert!(quest_completed(&world, PLAYER, Q10780));

    set_level(&mut world, PLAYER, 52);
    talk(&mut world, bacon, Q10781);
    event(&mut world, bacon, Q10781, "33846-05.htm");
    for _ in 0..80 {
        kill(&mut world, 23310);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10781), Some(2));
    event(&mut world, bacon, Q10781, "33846-08.html");
    assert!(quest_completed(&world, PLAYER, Q10781));
}
