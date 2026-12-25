//! Levels 70–75 at the Wall of Argos: Kekropus's letters (10414 fighters,
//! 10415 mages), the Eye of Argos and Daimon (10416, 10417), and the Ertheia
//! line (10795–10797); and the Goddard-side dailies and repeatables (476,
//! 485, 621, 763).

use super::fields_of_massacre_tests::letter;
use super::forsaken_plains_tests::stand_at;
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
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

const Q476: &str = "Q00476_PlainMission";
const Q485: &str = "Q00485_HotSpringWater";
const Q621: &str = "Q00621_EggDelivery";
const Q763: &str = "Q00763_ADauntingTask";
const ADVENTURER: i32 = 32327;

/// 476: forty-five of each beast, Andrei pays, and he has no more work
/// today.
#[test]
fn q476_plain_mission() {
    let (mut world, mut rx) = ti_world(65);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let andrei = npc_here(&mut world, ANDREI);
    talk(&mut world, adventurer, Q476);
    event(&mut world, adventurer, Q476, "32327-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q476), Some(1));
    for monster in [21278, 21283, 21288, 21290] {
        for _ in 0..50 {
            kill(&mut world, monster);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q476), Some(2));
    talk(&mut world, andrei, Q476);
    assert!(quest_completed(&world, PLAYER, Q476));
    drain(&mut rx);
    talk(&mut world, andrei, Q476);
    assert!(any_html(&mut rx).contains("three times a day"));
}

/// 485: forty samples, then Walderal pays.
#[test]
fn q485_hot_spring_water() {
    let (mut world, _rx) = ti_world(70);
    let adventurer = npc_here(&mut world, ADVENTURER);
    let walderal = npc_here(&mut world, 30844);
    talk(&mut world, adventurer, Q485);
    event(&mut world, adventurer, Q485, "32327-04.htm");
    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q485) == Some(2) {
            break;
        }
        kill(&mut world, 21314);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q485), Some(2));
    assert_eq!(item_count(&world, PLAYER, 19497), 40);
    talk(&mut world, walderal, Q485);
    assert!(quest_completed(&world, PLAYER, Q485));
    assert_eq!(item_count(&world, PLAYER, 19497), 0);
}

/// Round 6: Java's 485 (and 488, 489, and eleven other scripts) calls the
/// `giveItemRandomly` overload that passes no NPC, so a champion's kill
/// brings one sample, not the champion's multiple.
#[test]
fn q485_drop_takes_no_champion_bonus() {
    let (mut world, _rx) = ti_world(70);
    world.cfg.champion = data::config::ChampionConfig {
        enable: true,
        rewards_amount: 5.0,
        ..Default::default()
    };
    world.cfg.rates.quest_item_drop_amount_multiplier = 1.0;
    let adventurer = npc_here(&mut world, ADVENTURER);
    talk(&mut world, adventurer, Q485);
    event(&mut world, adventurer, Q485, "32327-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q485), Some(1));
    let mob = npc_here(&mut world, 21314);
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&mob)
        .unwrap()
        .champion = true;
    // Every roll of the kill hits, the quest's included.
    world.force_rolls([0; 1000]);
    game_loop::npc::death::npc_do_die(&mut world, mob, PLAYER);
    world.clear_forced_rolls();
    assert_eq!(item_count(&world, PLAYER, 19497), 1);
}

/// 621: five eggs out, five prices back, and Valentine's reward.
#[test]
fn q621_egg_delivery() {
    let (mut world, _rx) = ti_world(67);
    let jeremy = npc_here(&mut world, 31521);
    talk(&mut world, jeremy, Q621);
    event(&mut world, jeremy, Q621, "31521-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q621), Some(0), "F176: level 68");
    set_level(&mut world, PLAYER, 68);
    talk(&mut world, jeremy, Q621);
    event(&mut world, jeremy, Q621, "31521-03.htm");
    assert_eq!(item_count(&world, PLAYER, 7195), 5);
    for (npc, cond) in [(31543, 2), (31544, 3), (31545, 4), (31546, 5), (31547, 6)] {
        let oid = npc_here(&mut world, npc);
        event(&mut world, oid, Q621, &format!("{npc}-02.html"));
        assert_eq!(quest_cond(&world, PLAYER, Q621), Some(cond));
    }
    assert_eq!(item_count(&world, PLAYER, 7196), 5);
    event(&mut world, jeremy, Q621, "31521-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q621), Some(7));
    let valentine = npc_here(&mut world, 31584);
    event(&mut world, valentine, Q621, "31584-02.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q621),
        None,
        "repeatable: the state is dropped"
    );
}

/// 763, F196: Janitt's button works only at Janitt and only before the
/// hunt, and Andrei's reminder page exists.
#[test]
fn q763_a_daunting_task() {
    let (mut world, mut rx) = ti_world(70);
    let andrei = npc_here(&mut world, ANDREI);
    let janitt = npc_here(&mut world, JANITT);
    talk(&mut world, andrei, Q763);
    event(&mut world, andrei, Q763, "31292-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q763), Some(1));
    drain(&mut rx);
    talk(&mut world, andrei, Q763);
    assert!(any_html(&mut rx).contains("I will tell you again"));
    event(&mut world, andrei, Q763, "33851-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q763),
        Some(1),
        "F196: not at Andrei"
    );
    event(&mut world, janitt, Q763, "33851-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q763), Some(2));
    for _ in 0..200 {
        kill(&mut world, 21295);
        kill(&mut world, 21294);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q763), Some(3));
    event(&mut world, janitt, Q763, "33851-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q763),
        Some(3),
        "F196: no step back"
    );
    event(&mut world, andrei, Q763, "31292-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q763), None, "repeatable");
    assert_eq!(item_count(&world, PLAYER, 36672), 0);
}
