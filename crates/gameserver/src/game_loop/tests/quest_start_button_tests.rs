//! F176: a start button answers only those whom the start NPC would offer the
//! quest to, whatever the client sends.

use super::talking_island_tests::{PLAYER, npc_here, ti_world};
use super::*;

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
        world
            .objects
            .get_component_mut::<model::components::social::Quests>(&PLAYER)
            .unwrap()
            .0
            .entry(quest.to_string())
            .or_default();
        let items = world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .items()
            .len();
        event(&mut world, npc, quest, button);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(0), "{quest}");
        let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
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
