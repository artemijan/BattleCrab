//! Levels 40–45 on Alligator Island: Kekropus' Letter (10390), Eli's and
//! Iason's quests (10391, 10392), Enron's two leather hunts (10460, 744).

use super::talking_island_tests::{PLAYER, complete, event, kill, npc_here, talk, ti_world};
use super::*;

const Q10390: &str = "Q10390_KekropusLetter";
const Q10391: &str = "Q10391_ASuspiciousHelper";
const Q10392: &str = "Q10392_FailureAndItsConsequences";
const Q10460: &str = "Q10460_ReturnOfTheAlligatorHunter";
const Q744: &str = "Q00744_TheAlligatorHunterReturns";

const RAYMOND: i32 = 30289;
const RAINS: i32 = 30288;
const BATHIS: i32 = 30332;
const GOSTA: i32 = 30916;
const ELI: i32 = 33858;
const IASON: i32 = 33859;
const ENRON: i32 = 33860;
const CHEL: i32 = 33861;
const FLUTTER: i32 = 30677;

const HUMAN_MAGE: i32 = 10;

/// The player's own master offers the letter, another master doesn't;
/// Bathis's letter, the Heine and Alligator Island scrolls, and Eli pays.
/// F171: no start outside levels 40–45.
#[test]
fn q10390_kekropus_letter() {
    let (mut world, mut rx) = ti_world(40);
    set_level_race_class(&mut world, PLAYER, 40, 0, HUMAN_MAGE);
    complete(&mut world, "Q10360_CertificationOfFate");
    let raymond = npc_here(&mut world, RAYMOND);
    let rains = npc_here(&mut world, RAINS);
    let bathis = npc_here(&mut world, BATHIS);
    let gosta = npc_here(&mut world, GOSTA);
    let eli = npc_here(&mut world, ELI);
    drain(&mut rx);
    talk(&mut world, rains, Q10390);
    assert!(
        any_html(&mut rx).contains("see your own grand master"),
        "a fighters' master"
    );
    talk(&mut world, raymond, Q10390);
    assert!(
        any_html(&mut rx).contains("urgent business"),
        "the mage's master"
    );

    set_level(&mut world, PLAYER, 46);
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10390), Some(1), "F171");
    set_level(&mut world, PLAYER, 40);
    event(&mut world, raymond, Q10390, "30289-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10390), Some(1));

    event(&mut world, bathis, Q10390, "30332-09.html");
    assert_eq!(item_count(&world, PLAYER, 36706), 1, "the letter");
    drain(&mut rx);
    event(&mut world, bathis, Q10390, "popup-letter.html");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TUTORIAL_SHOW_HTML)
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10390), Some(2));
    event(&mut world, bathis, Q10390, "30332-11.html");
    assert_eq!(item_count(&world, PLAYER, 37112), 1, "Heine scroll");
    event(&mut world, gosta, Q10390, "30916-03.html");
    assert_eq!(
        item_count(&world, PLAYER, 37025),
        1,
        "Alligator Island scroll"
    );
    event(&mut world, eli, Q10390, "33858-02.html");
    assert!(quest_completed(&world, PLAYER, Q10390));
}

/// Eli's card to Chel, Chel's material to Iason; then Iason's thirty
/// fragments (one to four a kill) go back to Eli.
#[test]
fn q10391_and_q10392_eli_and_iason() {
    let (mut world, _rx) = ti_world(40);
    let eli = npc_here(&mut world, ELI);
    let chel = npc_here(&mut world, CHEL);
    let iason = npc_here(&mut world, IASON);
    talk(&mut world, eli, Q10391);
    event(&mut world, eli, Q10391, "33858-04.htm");
    assert_eq!(item_count(&world, PLAYER, 36707), 1);
    event(&mut world, chel, Q10391, "33861-03.html");
    assert_eq!(item_count(&world, PLAYER, 36708), 1);
    event(&mut world, iason, Q10391, "33859-04.html");
    assert!(quest_completed(&world, PLAYER, Q10391));

    set_level(&mut world, PLAYER, 40);
    talk(&mut world, iason, Q10392);
    event(&mut world, iason, Q10392, "33859-04.htm");
    let mut kills = 0;
    while quest_cond(&world, PLAYER, Q10392) == Some(1) && kills < 300 {
        kill(&mut world, 20991);
        kills += 1;
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10392), Some(2));
    assert_eq!(item_count(&world, PLAYER, 36709), 30);
    assert!(kills < 30, "several fragments a kill: {kills} kills");
    event(&mut world, iason, Q10392, "33859-07.html");
    event(&mut world, eli, Q10392, "33858-04.html");
    assert!(quest_completed(&world, PLAYER, Q10392));
}

/// Enron's sixty leathers in three kinds (one or two a kill, each capped).
#[test]
fn q10460_sixty_leathers() {
    let (mut world, _rx) = ti_world(40);
    let enron = npc_here(&mut world, ENRON);
    talk(&mut world, enron, Q10460);
    event(&mut world, enron, Q10460, "33860-04.htm");
    for _ in 0..1000 {
        if quest_cond(&world, PLAYER, Q10460) == Some(2) {
            break;
        }
        kill(&mut world, 20135);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10460), Some(2));
    assert_eq!(
        (
            item_count(&world, PLAYER, 36710),
            item_count(&world, PLAYER, 36711),
            item_count(&world, PLAYER, 36712)
        ),
        (30, 20, 10)
    );
    event(&mut world, enron, Q10460, "33860-07.html");
    assert!(quest_completed(&world, PLAYER, Q10460));
}

/// 744 repeats: Bathis, Enron, 150 leathers, Flutter. F172: the start and
/// Enron's buttons show their pages.
#[test]
fn q744_repeats() {
    let (mut world, mut rx) = ti_world(40);
    let bathis = npc_here(&mut world, BATHIS);
    let enron = npc_here(&mut world, ENRON);
    let flutter = npc_here(&mut world, FLUTTER);
    for round in 0..2 {
        talk(&mut world, bathis, Q744);
        drain(&mut rx);
        event(&mut world, bathis, Q744, "captain_bathia_q0744_06.htm");
        assert_eq!(quest_cond(&world, PLAYER, Q744), Some(1), "round {round}");
        assert!(!any_html(&mut rx).is_empty(), "F172: the start page");
        event(&mut world, enron, Q744, "enron_q0744_03.htm");
        assert!(!any_html(&mut rx).is_empty(), "F172: Enron's page");
        for _ in 0..150 {
            kill(&mut world, 20135);
        }
        assert_eq!(quest_cond(&world, PLAYER, Q744), Some(3));
        event(
            &mut world,
            flutter,
            Q744,
            "head_blacksmith_flutter_q0744_03.htm",
        );
        assert_eq!(
            quest_cond(&world, PLAYER, Q744),
            None,
            "repeatable: cleared"
        );
        assert_eq!(item_count(&world, PLAYER, 47046), 0);
        set_level(&mut world, PLAYER, 40);
    }
}
