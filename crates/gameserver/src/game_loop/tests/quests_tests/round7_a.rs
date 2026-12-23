//! Round 7 parity (quests batch 1: Kekropus' letters 40–76, 10736, 10737):
//! the tests of the fixes in
//! `docs/salvation/parity-audit-2026-12-23-round7-quests-a.md`, on the real
//! templates and htmls.

use super::super::talking_island_tests::{PLAYER, complete, npc_here, ti_world};
use super::*;

/// A quest state in CREATED, as a talk to the quest's NPC leaves it.
fn create_quest(world: &mut World, quest: &str) {
    world
        .objects
        .get_component_mut::<crate::model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .entry(quest.to_string())
        .or_default();
}

/// Round 7: a master's start button for 10390 starts the letter only after
/// 10360, the condition Java's talk gate reads and its button does not.
#[test]
fn kekropus_letter_start_button_needs_10360() {
    const Q10390: &str = "Q10390_KekropusLetter";
    const HUMAN_MAGE: i32 = 10;
    let (mut world, _rx) = ti_world(40);
    set_level_race_class(&mut world, PLAYER, 40, 0, HUMAN_MAGE);
    let raymond = npc_here(&mut world, 30_289);
    create_quest(&mut world, Q10390);
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert!(!quest_started(&world, PLAYER, Q10390), "10360 not done");

    complete(&mut world, "Q10360_CertificationOfFate");
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10390), Some(1));
}

/// Round 7: Lugonnes's briefing for 10426 leads on to the accept page. The
/// shipped `33852-02.htm` and `-03.htm` buttons lacked `Script`, so in Java
/// the click went nowhere and the quest could not be taken.
#[test]
fn tayr_briefing_buttons_reach_the_script() {
    const Q10426: &str = "Q10426_AssassinationOfTheKetraOrcCommander";
    let (mut world, mut rx) = ti_world(76);
    let lugonnes = npc_here(&mut world, 33_852);
    create_quest(&mut world, Q10426);
    for (page, next) in [
        ("33852-02.htm", "33852-03.htm"),
        ("33852-03.htm", "33852-04.htm"),
    ] {
        drain(&mut rx);
        event(&mut world, lugonnes, Q10426, page);
        let html = any_html(&mut rx);
        assert!(
            html.contains(&format!("bypass -h Script {Q10426} {next}")),
            "{page}: {html}"
        );
    }
}
