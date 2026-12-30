//! Round 8 of the parity audit, quests batch 3: Ertheia, Queen Navari's
//! letters and the Seal line.

use super::super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::super::tauti_tests::give_quest;
use super::*;

/// 10774 and 10779 (`letters_from_the_queen.rs`): the town NPC's `-03`
/// step after it is done answers nothing and gives no second scroll, as
/// F194 made 10792's; the `-02` page still answers.
#[test]
fn a_letter_step_after_the_step_answers_nothing() {
    // (quest, town NPC, step, the scroll the step gives)
    let letters = [
        (
            "Q10774_LettersFromTheQueenCrumaTowerPart2",
            30070,
            "30070-03.html",
            39596,
        ),
        (
            "Q10779_LettersFromTheQueenSeaOfSpores",
            30191,
            "30191-03.html",
            39575,
        ),
    ];
    for (quest, npc_id, step, scroll) in letters {
        let (mut world, mut rx) = ti_world(52);
        set_level_race_class(&mut world, PLAYER, 52, 6, 182);
        give_quest(&mut world, PLAYER, quest, "3");
        let npc = npc_here(&mut world, npc_id);
        drain(&mut rx);
        event(&mut world, npc, quest, step);
        assert_eq!(any_html(&mut rx), "", "{quest}: no page");
        assert_eq!(item_count(&world, PLAYER, scroll), 0, "{quest}: no scroll");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3));

        event(&mut world, npc, quest, &step.replace("-03", "-02"));
        assert!(
            any_html(&mut rx).contains(step),
            "{quest}: the -02 page, with its button"
        );
    }
}

const B_Q10709: &str = "Q10709_TheStolenSeed";
const B_Q10776: &str = "Q10776_TheWrathOfTheGiants";
const B_Q10777: &str = "Q10777_ReportsFromCrumaTowerPart2";
const B_FLAGS: &str = "__compltdStateFlags";

fn b_script_value(world: &World, npc: i32) -> i32 {
    world
        .objects
        .get_component::<data::model::npc::Npc>(&npc)
        .map_or(0, |n| n.script_value)
}

/// 10709: the Cursed Giant Akum's kill moves the quest from cond 2 through
/// Java's `setCond(0)` to 3, so the quest log carries the step flags
/// (0x80000005: steps 1 and 3, step 2 skipped), and pays the fragment.
#[test]
fn b_q10709_akum_kill_goes_through_cond_zero() {
    let (mut world, _rx) = ti_world(58);
    give_quest(&mut world, PLAYER, B_Q10709, "2");
    let akum = npc_here(&mut world, 27520); // Cursed Giant Akum
    crate::game_loop::npc::death::npc_do_die(&mut world, akum, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, B_Q10709), Some(3));
    assert_eq!(
        quest_var_int(&world, PLAYER, B_Q10709, B_FLAGS),
        0x8000_0005u32 as i32
    );
    assert_eq!(item_count(&world, PLAYER, 39511), 1, "the normal fragment");
}

/// 10776: the destroyed device's `spawn_narsides` button, sent by hand at
/// Belkadhi, does not claim Belkadhi or wake Narsides; at the device it
/// does.
#[test]
fn b_q10776_narsides_wakes_only_at_the_device() {
    let (mut world, _rx) = ti_world(46);
    give_quest(&mut world, PLAYER, B_Q10776, "1");
    let belkadhi = npc_here(&mut world, 30485);
    event(&mut world, belkadhi, B_Q10776, "spawn_narsides");
    assert_eq!(quest_cond(&world, PLAYER, B_Q10776), Some(1));
    assert_eq!(b_script_value(&world, belkadhi), 0, "Belkadhi not claimed");

    let device = npc_here(&mut world, 32366);
    event(&mut world, device, B_Q10776, "spawn_narsides");
    assert_eq!(quest_cond(&world, PLAYER, B_Q10776), Some(2));
    assert_eq!(b_script_value(&world, device), PLAYER, "the device claimed");
}

/// 10777: the owl's `despawn` button, sent by hand at Belkadhi, does not
/// finish the step; at the owl it does.
#[test]
fn b_q10777_report_goes_only_by_the_owl() {
    let (mut world, _rx) = ti_world(46);
    give_quest(&mut world, PLAYER, B_Q10777, "1");
    let belkadhi = npc_here(&mut world, 30485);
    event(&mut world, belkadhi, B_Q10777, "despawn");
    assert_eq!(quest_cond(&world, PLAYER, B_Q10777), Some(1), "no owl");

    let owl = npc_here(&mut world, 33991); // Magic Owl
    event(&mut world, owl, B_Q10777, "despawn");
    assert_eq!(quest_cond(&world, PLAYER, B_Q10777), Some(2));
}

/// 10772's owl button, like 10777's: only at the owl.
#[test]
fn b_q10772_report_goes_only_by_the_owl() {
    const Q10772: &str = "Q10772_ReportsFromCrumaTowerPart1";
    let (mut world, _rx) = ti_world(45);
    give_quest(&mut world, PLAYER, Q10772, "1");
    let janssen = npc_here(&mut world, 30484);
    event(&mut world, janssen, Q10772, "despawn_owl");
    assert_eq!(quest_cond(&world, PLAYER, Q10772), Some(1), "no owl");

    let owl = npc_here(&mut world, 33991); // Magic Owl
    event(&mut world, owl, Q10772, "despawn_owl");
    assert_eq!(quest_cond(&world, PLAYER, Q10772), Some(2));
}

const C_Q10791: &str = "Q10791_TheManOfMystery";
const C_Q10794: &str = "Q10794_InvestigateTheForest";
const C_Q10797: &str = "Q10797_CrossingFate";

/// Which refusal page the three Ertheia quests answer with, in Java's order of
/// their start conditions; the last one is the quest before not being done.
#[test]
fn c_ertheia_refusals_name_the_condition_that_failed() {
    const ERTHEIA: i32 = 6;
    const HUMAN: i32 = 0;
    const MARAUDER: i32 = 184;
    const CLOUD_BREAKER: i32 = 185;
    const HUMAN_MAGE: i32 = 10;
    // (quest, its NPC, [(level, race, class, page)])
    let quests = [
        (
            C_Q10791,
            33847,
            vec![
                (64, ERTHEIA, MARAUDER, "no_level.html"),
                (65, HUMAN, HUMAN_MAGE, "noErtheia.html"),
                (65, ERTHEIA, CLOUD_BREAKER, "no_quest.html"),
                (65, ERTHEIA, MARAUDER, "restriction.html"),
            ],
        ),
        (
            C_Q10794,
            33849,
            vec![
                (65, HUMAN, HUMAN_MAGE, "33849-00.htm"),
                (64, ERTHEIA, CLOUD_BREAKER, "33849-01.htm"),
                (65, ERTHEIA, MARAUDER, "33849-01.htm"),
                (65, ERTHEIA, CLOUD_BREAKER, "restriction.html"),
            ],
        ),
        (
            C_Q10797,
            31683,
            vec![
                (69, ERTHEIA, MARAUDER, "no_level.html"),
                (70, HUMAN, HUMAN_MAGE, "noErtheia.html"),
                (70, ERTHEIA, MARAUDER, "restriction.html"),
            ],
        ),
    ];
    let (mut world, mut rx) = ti_world(65);
    world.data.root = data::DIST_GAME.to_string();
    for (quest, npc_id, rows) in quests {
        let npc = npc_here(&mut world, npc_id);
        for (level, race, class, page) in rows {
            set_level_race_class(&mut world, PLAYER, level, race, class);
            drain(&mut rx);
            talk(&mut world, npc, quest);
            assert_eq!(
                any_html(&mut rx),
                dist_page(&format!("data/scripts/quests/{quest}/{page}"), npc),
                "{quest}: level {level}, race {race}, class {class} gets {page}"
            );
        }
    }
}
