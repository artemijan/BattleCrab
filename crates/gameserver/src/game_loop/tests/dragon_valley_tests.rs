//! Levels 81–84: the Dragon Valley letters and hunts (10530–10532, 10534,
//! 10798–10800), Namo's daily (787) and Sally's mushrooms (10452).

use super::fields_of_massacre_tests::letter;
use super::forsaken_plains_tests::stand_at;
use super::level_74_to_79_tests::kill_until;
use super::level_80_tests::new_day;
use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::*;

const NAMO: i32 = 33973;
const HUMAN_DUELIST: (i32, i32) = (0, 88);
const ERTHEIA_FIGHTER: (i32, i32) = (6, 182);

fn as_(world: &mut World, (race, class): (i32, i32), level: i32) {
    set_level_race_class(world, PLAYER, level, race, class);
}

const Q10530: &str = "Q10530_KekropusLetterTheDragonsTransition";
const Q10798: &str = "Q10798_LettersFromTheQueenDragonValley";

/// Kekropus' letter for the other races, Navari's for Ertheia, both on to
/// Namo.
#[test]
fn dragon_valley_letters() {
    for (who, (id, quest), other, (giver, ext)) in [
        (
            HUMAN_DUELIST,
            (10530, Q10530),
            (10798, Q10798),
            (30121, "htm"),
        ),
        (
            ERTHEIA_FIGHTER,
            (10798, Q10798),
            (10530, Q10530),
            (30120, "html"),
        ),
    ] {
        let (mut world, _rx) = ti_world(81);
        as_(&mut world, who, 81);
        letter(&mut world, other.0);
        assert_eq!(
            quest_cond(&world, PLAYER, other.1),
            None,
            "the other letter"
        );
        letter(&mut world, id);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
        let giver_npc = npc_here(&mut world, giver);
        let namo = npc_here(&mut world, NAMO);
        stand_at(&mut world, giver_npc);
        event(&mut world, giver_npc, quest, &format!("{giver}-03.{ext}"));
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3));
        event(&mut world, namo, quest, "33973-03.html");
        assert!(quest_completed(&world, PLAYER, quest));
    }
}

const Q10531: &str = "Q10531_OddHappeningsAtDragonValley";
const Q10532: &str = "Q10532_UncoveringTheConspiracy";

/// Two hundred kills in each half of the valley. F204: the level-50
/// Headless Knight and the northern Emerald Dragon do not count in the
/// wrong half.
#[test]
fn q10531_and_q10532_valley_hunts() {
    let (mut world, _rx) = ti_world(81);
    let namo = npc_here(&mut world, NAMO);
    for (quest, wrong, right) in [(Q10531, 20146, 23440), (Q10532, 23426, 23433)] {
        talk(&mut world, namo, quest);
        event(&mut world, namo, quest, "33973-04.htm");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
        kill(&mut world, wrong);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
        for _ in 0..199 {
            kill(&mut world, right);
        }
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(1),
            "F204: {wrong} did not count"
        );
        kill(&mut world, right);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
        event(&mut world, namo, quest, "33973-06.htm");
        assert!(quest_completed(&world, PLAYER, quest));
        set_level(&mut world, PLAYER, 81);
    }
}

const Q10534: &str = "Q10534_HatchlingResearch";

/// Fifty hatchling flashes for Stena.
#[test]
fn q10534_hatchling_research() {
    let (mut world, _rx) = ti_world(81);
    let stena = npc_here(&mut world, 34221);
    talk(&mut world, stena, Q10534);
    event(&mut world, stena, Q10534, "34221-04.htm");
    kill_until(&mut world, Q10534, 23434, 1);
    assert_eq!(item_count(&world, PLAYER, 46735), 50);
    event(&mut world, stena, Q10534, "34221-07.html");
    assert!(quest_completed(&world, PLAYER, Q10534));
    assert_eq!(item_count(&world, PLAYER, 46735), 0);
}

const Q10799: &str = "Q10799_StrangeThingsAfootInTheValley";
const Q10800: &str = "Q10800_ReconnaissanceAtDragonValley";

/// The Ertheia pair: 10799 opens 10800. F204: Namo pays one of his six
/// stones and nothing else.
#[test]
fn q10799_and_q10800_ertheia_hunts() {
    let (mut world, _rx) = ti_world(81);
    let namo = npc_here(&mut world, NAMO);
    as_(&mut world, HUMAN_DUELIST, 81);
    talk(&mut world, namo, Q10799);
    event(&mut world, namo, Q10799, "33973-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10799), None, "Ertheia only");
    as_(&mut world, ERTHEIA_FIGHTER, 81);
    talk(&mut world, namo, Q10800);
    event(&mut world, namo, Q10800, "33973-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10800), None, "10799 first");
    for (quest, monster) in [(Q10799, 23440), (Q10800, 23433)] {
        talk(&mut world, namo, quest);
        event(&mut world, namo, quest, "33973-04.htm");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
        for _ in 0..200 {
            kill(&mut world, monster);
        }
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
        event(&mut world, namo, quest, "giveReward_6577");
        assert_eq!(item_count(&world, PLAYER, 6577), 0, "F204: not a stone");
        assert!(!quest_completed(&world, PLAYER, quest));
        let before = item_count(&world, PLAYER, 9546);
        event(&mut world, namo, quest, "giveReward_9546");
        assert!(quest_completed(&world, PLAYER, quest));
        assert_eq!(item_count(&world, PLAYER, 9546), before + 30);
        set_level(&mut world, PLAYER, 81);
    }
}

const Q10452: &str = "Q10452_IsItEdible";

/// One of each mushroom's spores and a leaf pouch. F204: Sally pays at the
/// end only, and a mushroom gives its own spore and no other.
#[test]
fn q10452_is_it_edible() {
    let (mut world, _rx) = ti_world(81);
    let sally = npc_here(&mut world, 32743);
    talk(&mut world, sally, Q10452);
    event(&mut world, sally, Q10452, "32743-03.htm");
    event(&mut world, sally, Q10452, "32743-07.html");
    assert!(
        !quest_completed(&world, PLAYER, Q10452),
        "F204: not at the start"
    );
    kill(&mut world, 18864);
    kill(&mut world, 18864);
    assert_eq!(item_count(&world, PLAYER, 36688), 1);
    assert_eq!(
        item_count(&world, PLAYER, 36689),
        0,
        "F204: not the sticky spore"
    );
    kill(&mut world, 18865);
    kill(&mut world, 18868);
    assert_eq!(quest_cond(&world, PLAYER, Q10452), Some(2));
    talk(&mut world, sally, Q10452);
    assert_eq!(quest_cond(&world, PLAYER, Q10452), Some(3));
    assert_eq!(item_count(&world, PLAYER, 36690), 0, "taken");
    event(&mut world, sally, Q10452, "32743-07.html");
    assert!(quest_completed(&world, PLAYER, Q10452));
}

const Q787: &str = "Q00787_TheRoleOfAWatcher";

/// Namo's Ertheia daily: 50 dust, then every hundred fragments adds a box.
/// F176: the start button does nothing for other races.
#[test]
fn q787_the_role_of_a_watcher() {
    let (mut world, _rx) = ti_world(81);
    let namo = npc_here(&mut world, NAMO);
    as_(&mut world, HUMAN_DUELIST, 81);
    created(&mut world, Q787);
    event(&mut world, namo, Q787, "33973-04.htm");
    assert_eq!(
        quest_cond(&world, PLAYER, Q787),
        Some(0),
        "F176: Ertheia only"
    );
    as_(&mut world, ERTHEIA_FIGHTER, 81);
    talk(&mut world, namo, Q787);
    event(&mut world, namo, Q787, "33973-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q787), Some(1));
    kill_until(&mut world, Q787, 23443, 1);
    assert_eq!(item_count(&world, PLAYER, 39736), 50);
    let fragments = item_count(&world, PLAYER, 39737);
    give_item(&mut world, PLAYER, 9_000_002, 39737, 250 - fragments);
    event(&mut world, namo, Q787, "33973-09.html");
    assert!(quest_completed(&world, PLAYER, Q787));
    assert_eq!(
        item_count(&world, PLAYER, 39728),
        3,
        "three hundreds' worth"
    );
    assert_eq!(item_count(&world, PLAYER, 39737), 0);
    set_level(&mut world, PLAYER, 81);
    talk(&mut world, namo, Q787);
    event(&mut world, namo, Q787, "33973-04.htm");
    assert!(quest_completed(&world, PLAYER, Q787), "once a day");
    new_day(&mut world, Q787);
    talk(&mut world, namo, Q787);
    event(&mut world, namo, Q787, "33973-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q787), Some(1));
}
