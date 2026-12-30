//! F176: a start button answers only those whom the start NPC would offer the
//! quest to, whatever the client sends.

use super::*;
use crate::game_loop::testutils::story::{PLAYER, complete, created, npc_here, ti_world};

/// `(start NPC, quest, start button)`, each with a gate that a human at level
/// 1 without any quest behind them fails.
const STARTS: [(i32, &str, &str); 17] = [
    (30565, "Q10332_ToughRoad", "30565-02.html"),
    (30332, "Q10333_DisappearedSakum", "30332-05.html"),
    (33509, "Q10336_DividedSakumKanilov", "33509-03.html"),
    (33963, "Q10756_AnInterdimensionalDraft", "33963-05.htm"),
    (33966, "Q10764_FreeSpirit", "33966-03.htm"),
    (33510, "Q10358_DividedSakumPoslof", "33510-03.html"),
    (30070, "Q00137_TempleChampionPart1", "30070-02.htm"),
    (30067, "Q00134_TempleMissionary", "30067-03.htm"),
    (30894, "Q00141_ShadowFoxPart3", "30894-03.htm"),
    (33858, "Q10391_ASuspiciousHelper", "33858-04.htm"),
    (30485, "Q10776_TheWrathOfTheGiants", "30485-03.htm"),
    (30838, "Q00033_MakeAPairOfDressShoes", "30838-03.htm"),
    // Round 5: the Ertheia-only starts that had no gate.
    (33952, "Q10743_StrangeFungus", "33952-03.htm"),
    (33953, "Q10744_StrongerThanSteel", "33953-03.htm"),
    (33933, "Q10746_SeeTheWorld", "33933-02.htm"),
    // Round 6: Sebion's level 18 and Dolkin's Ertheia-only offer.
    (32978, "Q10331_StartOfFate", "32978-03.htm"),
    (33954, "Q10745_TheSecretIngredients", "33954-02.htm"),
];

#[test]
fn a_start_button_checks_the_npcs_offer() {
    for (npc, quest, button) in STARTS {
        let (mut world, _rx) = ti_world(1);
        let npc = npc_here(&mut world, npc);
        talk(&mut world, npc, quest);
        // A quest state from an earlier look at the offer.
        created(&mut world, quest);
        let items = world.bag(PLAYER).items().len();
        event(&mut world, npc, quest, button);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(0), "{quest}");
        let inv = world.bag(PLAYER);
        assert_eq!(inv.items().len(), items, "{quest} gave something");
    }
}

/// The same press starts it for a player who is offered it.
#[test]
fn a_start_button_starts_an_offered_quest() {
    for (level, (npc, quest, button)) in [(40, STARTS[7]), (85, STARTS[11])] {
        let (mut world, _rx) = ti_world(level);
        let npc = npc_here(&mut world, npc);
        talk(&mut world, npc, quest);
        event(&mut world, npc, quest, button);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
    }
}

/// A master's start button for 10390 starts the letter only after
/// 10360, the condition Java's talk gate reads and its button does not.
#[test]
fn kekropus_letter_start_button_needs_10360() {
    const Q10390: &str = "Q10390_KekropusLetter";
    const HUMAN_MAGE: i32 = 10;
    let (mut world, _rx) = ti_world(40);
    set_level_race_class(&mut world, PLAYER, 40, 0, HUMAN_MAGE);
    let raymond = npc_here(&mut world, 30_289);
    created(&mut world, Q10390);
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert!(!quest_started(&world, PLAYER, Q10390), "10360 not done");

    complete(&mut world, "Q10360_CertificationOfFate");
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10390), Some(1));
}
