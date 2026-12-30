//! Round 22, quests batch 6: Penny's missions and the area dailies. Penny's
//! reward button before the mission is done answers with Java's "not yet"
//! page, and pays nothing.

use super::penny_missions_tests::PENNY;
use super::*;
use crate::game_loop::testutils::story::{PLAYER, guild_points, npc_here, ti_world};

/// Talks to Penny, takes `quest` with `start`, and clicks `reward` at once.
fn reward_too_early(
    level: i32,
    amity_points: i32,
    quest: &str,
    start: &str,
    reward: &str,
) -> String {
    let (mut world, mut rx) = ti_world(level);
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "ADVENTURE_GUILD", amity_points);
    let penny = npc_here(&mut world, PENNY);
    talk(&mut world, penny, quest);
    // Not taken yet: no page at all.
    drain(&mut rx);
    event(&mut world, penny, quest, reward);
    assert_eq!(any_html(&mut rx), "", "{quest}: not taken");
    event(&mut world, penny, quest, start);
    assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
    drain(&mut rx);
    event(&mut world, penny, quest, reward);
    let page = any_html(&mut rx);
    assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
    assert!(!quest_completed(&world, PLAYER, quest), "{quest}");
    assert_eq!(guild_points(&world), amity_points, "{quest}: no pay");
    page
}

/// 562, 565 and 566: "34413-08.html", the way to the host.
#[test]
fn q562_family_reward_too_early_answers_not_yet() {
    for (quest, level, points) in [
        ("Q00562_BasicMissionAltarOfEvil", 85, 0),
        ("Q00565_BasicMissionFairySettlementWest", 88, 9601),
        ("Q00566_BasicMissionFairySettlementEast", 90, 40000),
    ] {
        let page = reward_too_early(level, points, quest, "34413-04.htm", "34413-07.html");
        assert!(
            page.contains("Do the mission that Lapathia gives"),
            "{quest}: {page}"
        );
    }
}

/// 563: "34413-07.html", the way to Vollodos.
#[test]
fn q563_reward_too_early_answers_not_yet() {
    let quest = "Q00563_BasicMissionBloodySwampland";
    let page = reward_too_early(86, 0, quest, "34413-04.htm", "34413-06.html");
    assert!(page.contains("Vollodos the Grocer"), "{page}");
}

/// 567 and 568: "34413-08.html".
#[test]
fn q567_q568_reward_too_early_answers_not_yet() {
    for quest in [
        "Q00567_BasicMissionIsleOfSouls",
        "Q00568_SpecialMissionNornilsCave",
    ] {
        let page = reward_too_early(93, 40000, quest, "34413-04.htm", "34413-10.html");
        assert!(
            page.contains("Do the mission that Lapathia gives"),
            "{quest}: {page}"
        );
    }
}
