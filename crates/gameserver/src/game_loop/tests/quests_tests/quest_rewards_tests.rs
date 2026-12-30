//! What the quests pay, and to whom: on the real templates and htmls.

use super::*;
use crate::game_loop::testutils::story::{PLAYER, give_quest, npc_here, talk_page, ti_world};

/// Leona's most common prize for 775 is the Blackbird Clan Basic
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

/// Nerupa pays 675's largest mission with Java's 7,486,978 adena,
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

/// 841, 843 and 846 pay whatever the level, as Java's do: a player who has
/// since lost a level still gets the box. The port had added a level gate that
/// made Irene (841) and Dinford (846) answer nothing.
#[test]
fn a_supply_box_is_paid_below_the_quests_level() {
    // (quest, its number, a level short, cond, NPC, the basic box)
    for (quest, ask, level, cond, npc_id, supply_box) in [
        (
            "Q00841_ContaminationContainment",
            841,
            101,
            "5",
            34_233,
            47_178,
        ),
        ("Q00843_GiantEvolutionControl", 843, 99, "4", 34_237, 47_184),
        ("Q00846_BuildingUpStrength", 846, 100, "5", 34_236, 47_175),
    ] {
        let (mut world, _rx) = ti_world(level);
        give_quest(&mut world, PLAYER, quest, cond);
        let npc = npc_here(&mut world, npc_id);
        world.force_rolls([0]);
        menu(&mut world, PLAYER, npc, ask, 3101);
        assert!(quest_completed(&world, PLAYER, quest), "{quest}");
        assert_eq!(item_count(&world, PLAYER, supply_box), 1, "{quest}");
    }
}

/// 460: Filaur takes the fragments only with all twenty of them, as Java's
/// talk asks; his button is held to the same.
#[test]
fn q460_filaur_wants_the_twenty_fragments() {
    const Q460: &str = "Q00460_PreciousResearchMaterial";
    const FILAUR: i32 = 30535;
    const PROOF_OF_FIDELITY: i32 = 19450;
    const TEREDOR_EGG_FRAGMENT: i32 = 17735;
    let (mut world, mut rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q460, "2");
    let filaur = npc_here(&mut world, FILAUR);
    give_item(&mut world, PLAYER, 990_001, TEREDOR_EGG_FRAGMENT, 19);
    assert!(!talk_page(&mut world, &mut rx, filaur, Q460).contains("What's that you're holding"));
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_FIDELITY), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q460), Some(2));

    give_item(&mut world, PLAYER, 990_002, TEREDOR_EGG_FRAGMENT, 1);
    assert!(talk_page(&mut world, &mut rx, filaur, Q460).contains("What's that you're holding"));
    event(&mut world, filaur, Q460, "30535-02.html");
    assert_eq!(item_count(&world, PLAYER, PROOF_OF_FIDELITY), 3);
    assert_eq!(item_count(&world, PLAYER, TEREDOR_EGG_FRAGMENT), 0);
}

/// 905: the pay buttons want level 85, as every button does in Java.
#[test]
fn q905_pay_wants_level_85() {
    const Q905: &str = "Q00905_RefinedDragonBlood";
    let (mut world, _rx) = ti_world(84);
    give_quest(&mut world, PLAYER, Q905, "2");
    let soul = npc_here(&mut world, 32864);
    event(&mut world, soul, Q905, "32864-11.html");
    assert_eq!(item_count(&world, PLAYER, 21903), 0);

    set_level(&mut world, PLAYER, 85);
    event(&mut world, soul, Q905, "32864-11.html");
    assert_eq!(item_count(&world, PLAYER, 21903), 1);
}
