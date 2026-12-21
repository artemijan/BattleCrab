//! Levels 61–65 in the Fields of Massacre: Kekropus's and Navari's letters
//! (10404, 10785) and Shuvann's quests after them (10405, 10406, 10710;
//! 10786, 10787).

use super::forsaken_plains_tests::{first_of, stand_at};
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10404: &str = "Q10404_KekropusLetterAHiddenMeaning";
const Q10405: &str = "Q10405_KartiasSeed";
const Q10406: &str = "Q10406_BeforeDarknessBearsFruit";
const Q10710: &str = "Q10710_LifeEnergyRepository";
const Q10785: &str = "Q10785_LettersFromTheQueenFieldsOfMassacre";
const Q10786: &str = "Q10786_ResidentProblemSolver";
const Q10787: &str = "Q10787_ASpyMission";

const PATERSON: i32 = 33864;
const SHUVANN: i32 = 33867;
const ORVEN: i32 = 30857;
const CONTROL_DEVICE: i32 = 33961;
const LIFE_ENERGY: i32 = 33962;
const EMBRYO: i32 = 27521;
const SUSPICIOUS_BOX: i32 = 33994;
const EMBRYO_PURIFIER: i32 = 27540;

fn letter(world: &mut World, id: i32) {
    crate::game_loop::quests::dispatch::notify_tutorial_mark(world, 1, PLAYER, id);
    crate::game_loop::quests::dispatch::handle_tutorial_bypass(
        world,
        1,
        &format!("Q{id}_teleport"),
        true,
    );
}

/// Kekropus's letter to Shuvann, a hundred seeds, ten flowers, and the
/// repository. F190: "action" works at the repository, not at 10709's
/// control device.
#[test]
fn q10404_to_q10710_the_life_energy_repository() {
    let (mut world, _rx) = ti_world(61);
    letter(&mut world, 10404);
    assert_eq!(quest_cond(&world, PLAYER, Q10404), Some(2));
    let paterson = npc_here(&mut world, PATERSON);
    stand_at(&mut world, paterson);
    let shuvann = npc_here(&mut world, SHUVANN);
    event(&mut world, paterson, Q10404, "33864-03.html");
    event(&mut world, shuvann, Q10404, "33867-02.html");
    assert!(quest_completed(&world, PLAYER, Q10404));

    set_level(&mut world, PLAYER, 61);
    talk(&mut world, shuvann, Q10406);
    event(&mut world, shuvann, Q10406, "33867-04.htm");
    assert!(!quest_started(&world, PLAYER, Q10406), "F176: 10405 first");
    talk(&mut world, shuvann, Q10405);
    event(&mut world, shuvann, Q10405, "33867-04.htm");
    for _ in 0..100 {
        kill(&mut world, 21001);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10405), Some(2));
    event(&mut world, shuvann, Q10405, "33867-07.html");
    assert!(quest_completed(&world, PLAYER, Q10405));

    set_level(&mut world, PLAYER, 61);
    talk(&mut world, shuvann, Q10406);
    event(&mut world, shuvann, Q10406, "33867-04.htm");
    for _ in 0..10 {
        kill(&mut world, 19470);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10406), Some(2));
    event(&mut world, shuvann, Q10406, "33867-07.html");
    assert!(quest_completed(&world, PLAYER, Q10406));

    set_level(&mut world, PLAYER, 61);
    talk(&mut world, shuvann, Q10710);
    event(&mut world, shuvann, Q10710, "33867-04.htm");
    let device = npc_here(&mut world, CONTROL_DEVICE);
    event(&mut world, device, Q10710, "action");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10710),
        Some(1),
        "F190: not the device"
    );
    let repository = npc_here(&mut world, LIFE_ENERGY);
    event(&mut world, repository, Q10710, "action");
    assert_eq!(quest_cond(&world, PLAYER, Q10710), Some(2));
    let embryos = world.npcs_by_id.get(&EMBRYO).map_or(0, Vec::len);
    assert_eq!(embryos, 5);
    let embryo = first_of(&world, EMBRYO).unwrap();
    assert!(
        hate_on(&world, embryo, PLAYER) >= 999.0,
        "the embryos go for the player"
    );
    event(&mut world, shuvann, Q10710, "33867-07.html");
    assert!(quest_completed(&world, PLAYER, Q10710));
}

/// Navari's letter, 150 kills, the suspicious boxes. F191: the search works
/// only at a box; the box rouses the purifiers and vanishes.
#[test]
fn q10785_to_q10787_a_spy_mission() {
    let (mut world, _rx) = ti_world(61);
    set_level_race_class(&mut world, PLAYER, 61, 6, 182);
    letter(&mut world, 10785);
    assert_eq!(quest_cond(&world, PLAYER, Q10785), Some(2));
    let orven = npc_here(&mut world, ORVEN);
    stand_at(&mut world, orven);
    let shuvann = npc_here(&mut world, SHUVANN);
    event(&mut world, orven, Q10785, "30857-03.html");
    event(&mut world, shuvann, Q10785, "33867-03.html");
    assert!(quest_completed(&world, PLAYER, Q10785));

    set_level(&mut world, PLAYER, 61);
    talk(&mut world, shuvann, Q10786);
    event(&mut world, shuvann, Q10786, "33867-05.htm");
    for _ in 0..150 {
        kill(&mut world, 20674);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10786), Some(2));
    event(&mut world, shuvann, Q10786, "33867-08.html");
    assert!(quest_completed(&world, PLAYER, Q10786));

    set_level(&mut world, PLAYER, 61);
    talk(&mut world, shuvann, Q10787);
    event(&mut world, shuvann, Q10787, "33867-05.htm");
    for _ in 0..50 {
        event(&mut world, shuvann, Q10787, "33994-02.html");
    }
    assert_eq!(
        quest_cond(&world, PLAYER, Q10787),
        Some(1),
        "F191: not at Shuvann"
    );
    for _ in 0..200 {
        if quest_cond(&world, PLAYER, Q10787) == Some(2) {
            break;
        }
        let bx = npc_here(&mut world, SUSPICIOUS_BOX);
        let purifier = npc_here(&mut world, EMBRYO_PURIFIER);
        event(&mut world, bx, Q10787, "33994-02.html");
        assert!(
            hate_on(&world, purifier, PLAYER) >= 999.0,
            "the purifier wakes"
        );
        advance_ticks(&mut world, 20);
        assert!(
            !world
                .npcs_by_id
                .get(&SUSPICIOUS_BOX)
                .is_some_and(|v| v.contains(&bx)),
            "the box vanishes"
        );
    }
    assert_eq!(item_count(&world, PLAYER, 39724), 1);
    event(&mut world, shuvann, Q10787, "33867-08.html");
    assert!(quest_completed(&world, PLAYER, Q10787));
}

const Q748: &str = "Q00748_EndlessRevenge";

/// Paterson, Shuvann, 200 marks, Mathias; repeatable. F193: the accept
/// button shows its page. F176: no start on a subclass or past 64.
#[test]
fn q748_endless_revenge() {
    let (mut world, mut rx) = ti_world(65);
    let paterson = npc_here(&mut world, PATERSON);
    let shuvann = npc_here(&mut world, SHUVANN);
    let mathias = npc_here(&mut world, 31340);
    talk(&mut world, paterson, Q748);
    event(&mut world, paterson, Q748, "petterzan_q0748_06.htm");
    assert!(!quest_started(&world, PLAYER, Q748), "F176: 61–64");
    set_level(&mut world, PLAYER, 64);
    talk(&mut world, paterson, Q748);
    drain(&mut rx);
    event(&mut world, paterson, Q748, "petterzan_q0748_06.htm");
    assert!(
        any_html(&mut rx).contains("Shuvann"),
        "F193: the page shows"
    );
    event(&mut world, shuvann, Q748, "schwann_q0748_03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q748), Some(2));
    for _ in 0..200 {
        kill(&mut world, 21001);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q748), Some(3));
    event(&mut world, mathias, Q748, "captain_mathias_q0748_03.htm");
    assert_eq!(item_count(&world, PLAYER, 47053), 0);
    assert!(!quest_started(&world, PLAYER, Q748));
    set_level(&mut world, PLAYER, 64);
    talk(&mut world, paterson, Q748);
    event(&mut world, paterson, Q748, "petterzan_q0748_06.htm");
    assert!(quest_started(&world, PLAYER, Q748), "repeatable");
}
