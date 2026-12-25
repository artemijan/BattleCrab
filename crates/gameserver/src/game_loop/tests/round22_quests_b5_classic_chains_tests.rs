//! Round 22 parity: quests batch 5, the classic chains at 40–64 — Temple and
//! Shadow Fox, Nikola 183–191, the Ice Merchant, the outlaw hunts
//! (`docs/salvation/parity-audit-2026-12-24-round22-quests-b5-classic-chains.md`).

use super::talking_island_tests::{PLAYER, SPOT, complete, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;

const Q115: &str = "Q00115_TheOtherSideOfTruth";
const Q134: &str = "Q00134_TempleMissionary";
const Q139: &str = "Q00139_ShadowFoxPart1";
const Q141: &str = "Q00141_ShadowFoxPart3";
const Q183: &str = "Q00183_RelicExploration";
const Q184: &str = "Q00184_ArtOfPersuasion";
const Q186: &str = "Q00186_ContractExecution";
const Q371: &str = "Q00371_ShrieksOfGhosts";
const Q386: &str = "Q00386_StolenDignity";
const Q482: &str = "Q00482_RecertificationOfValue";
const Q483: &str = "Q00483_IntendedTactic";
const Q648: &str = "Q00648_AnIceMerchantsDream";
const Q744: &str = "Q00744_TheAlligatorHunterReturns";
const Q762: &str = "Q00762_AnOminousRequest";

const ADENA: i32 = 57;

fn set_var(world: &mut World, quest: &str, key: &str, value: &str) {
    world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap()
        .0
        .get_mut(quest)
        .unwrap()
        .vars
        .insert(key.to_string(), value.to_string());
}

/// A finished daily whose reset has passed.
fn reset_daily(world: &mut World, quest: &str) {
    give_quest(world, PLAYER, quest, "1");
    complete(world, quest);
    set_var(world, quest, model::quest::RESTART_VAR, "0");
}

fn html_world(level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(level);
    world.data.root = data::DIST_GAME.to_string();
    (world, rx)
}

/// 134: Glyvka's go-ahead no longer sends a quest past it back to cond 2,
/// and Rouke does not answer it.
#[test]
fn a_q00134_glyvka_go_ahead_takes_its_own_step_at_glyvka() {
    let (mut world, _rx) = ti_world(40);
    let glyvka = npc_here(&mut world, 30067);
    let rouke = npc_here(&mut world, 31418);
    give_quest(&mut world, PLAYER, Q134, "4");
    event(&mut world, glyvka, Q134, "30067-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q134), Some(4), "no reset");

    give_quest(&mut world, PLAYER, Q134, "1");
    event(&mut world, rouke, Q134, "30067-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q134), Some(1), "not at Rouke");
    event(&mut world, glyvka, Q134, "30067-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q134), Some(2));
}

/// 139: Mia's "talk" flag cannot be set at the hunt, so her reward button
/// stays shut until the fragments are handed in.
#[test]
fn a_q00139_no_reward_without_the_fragments() {
    let (mut world, _rx) = ti_world(40);
    let mia = npc_here(&mut world, 30896);
    give_quest(&mut world, PLAYER, Q139, "2");
    event(&mut world, mia, Q139, "30896-11.html");
    event(&mut world, mia, Q139, "30896-19.html");
    assert_eq!(quest_cond(&world, PLAYER, Q139), Some(2), "still hunting");
    assert_eq!(item_count(&world, PLAYER, ADENA), 0, "nothing paid");
}

/// 141: Natools's go-ahead does not send a finished hunt back to cond 2.
#[test]
fn a_q00141_go_ahead_does_not_undo_the_hunt() {
    let (mut world, _rx) = ti_world(40);
    let natools = npc_here(&mut world, 30894);
    give_quest(&mut world, PLAYER, Q141, "4");
    event(&mut world, natools, Q141, "30894-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q141), Some(4));
}

/// 184: Nikola's low-level offer opens (Java named `30621-02.html`; the
/// file is `.htm`).
#[test]
fn a_q00184_low_level_offer_page_opens() {
    let (mut world, mut rx) = html_world(39);
    give_quest(&mut world, PLAYER, Q183, "1");
    complete(&mut world, Q183);
    let nikola = npc_here(&mut world, 30621);
    drain(&mut rx);
    talk(&mut world, nikola, Q184);
    let html = any_html(&mut rx);
    assert!(html.contains("level 40 and above"), "{html}");
}

/// 186: Luka's reward button pays at Luka only.
#[test]
fn a_q00186_luka_pays_at_luka_only() {
    let (mut world, _rx) = ti_world(45);
    let lorain = npc_here(&mut world, 30673);
    let luka = npc_here(&mut world, 31437);
    give_quest(&mut world, PLAYER, Q186, "2");
    set_var(&mut world, Q186, "memoState", "3");
    event(&mut world, lorain, Q186, "31437-06.html");
    assert_eq!(
        quest_state(&world, PLAYER, Q186),
        Some(model::quest::state::STARTED)
    );
    assert_eq!(item_count(&world, PLAYER, ADENA), 0);
    event(&mut world, luka, Q186, "31437-06.html");
    assert_eq!(
        quest_state(&world, PLAYER, Q186),
        Some(model::quest::state::COMPLETED)
    );
    assert!(item_count(&world, PLAYER, ADENA) > 0);
}

/// 115: Rafforty's step button, sent by hand at Misa, does not move the
/// quest; at Rafforty it does.
#[test]
fn a_q00115_rafforty_buttons_only_at_rafforty() {
    let (mut world, _rx) = ti_world(60);
    let misa = npc_here(&mut world, 32018);
    let rafforty = npc_here(&mut world, 32020);
    give_quest(&mut world, PLAYER, Q115, "4");
    event(&mut world, misa, Q115, "32020-15.html");
    assert_eq!(quest_cond(&world, PLAYER, Q115), Some(4));
    event(&mut world, rafforty, Q115, "32020-15.html");
    assert_eq!(quest_cond(&world, PLAYER, Q115), Some(5));
}

/// 648: Rafforty buys the crystals; the ice shelf does not.
#[test]
fn a_q00648_crystals_sell_at_rafforty_only() {
    let (mut world, _rx) = ti_world(60);
    let shelf = npc_here(&mut world, 32023);
    let rafforty = npc_here(&mut world, 32020);
    give_quest(&mut world, PLAYER, Q648, "2");
    give_item(&mut world, PLAYER, 992_648, 8077, 2); // Silver Ice Crystal
    event(&mut world, shelf, Q648, "REWARD");
    assert_eq!(item_count(&world, PLAYER, 8077), 2, "kept at the shelf");
    event(&mut world, rafforty, Q648, "REWARD");
    assert_eq!(item_count(&world, PLAYER, 8077), 0, "sold to Rafforty");
    assert!(item_count(&world, PLAYER, ADENA) >= 600);
}

/// 371: a player under 59 gets Reva's refusal (Java named `30867-03.htm`;
/// the file is `.html`, so the window came up blank).
#[test]
fn a_q00371_low_level_refusal_opens() {
    let (mut world, mut rx) = html_world(58);
    let reva = npc_here(&mut world, 30867);
    drain(&mut rx);
    talk(&mut world, reva, Q371);
    let html = any_html(&mut rx);
    assert!(html.contains("level 59 or above"), "{html}");
}

/// 386: the killer is a candidate wherever they stand (Java's
/// `getRandomPlayerFromParty` range-checks party members only).
#[test]
fn a_q00386_the_killer_far_off_still_gets_the_ore() {
    let (mut world, _rx) = ti_world(60);
    give_quest(&mut world, PLAYER, Q386, "1");
    let prefect =
        game_loop::npc::spawn::spawn_npc_at(&mut world, 21116, SPOT.0 + 5000, SPOT.1, SPOT.2, 0)
            .expect("spawned");
    world.force_rolls([0, 0, 0, 0]); // the killer, then the 487 ‰ ore roll
    crate::game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, prefect, 21116, false);
    assert!(
        item_count(&world, PLAYER, 6363) >= 1,
        "an ore for the killer"
    );
}

/// 482: Kyuori's `02` page leads on to `04` (Java's switch had no case for
/// it, so the button closed the window).
#[test]
fn a_q00482_kyuori_second_page_opens() {
    let (mut world, mut rx) = html_world(50);
    let kyuori = npc_here(&mut world, 33358);
    give_quest(&mut world, PLAYER, Q482, "2");
    drain(&mut rx);
    event(&mut world, kyuori, Q482, "oman_cuori_q0482_04.htm");
    let html = any_html(&mut rx);
    assert!(html.contains("monster clean up gig"), "{html}");
}

/// 483: the first talk after the daily reset offers the quest again (Java
/// reset the state and showed nothing).
#[test]
fn a_q00483_offer_right_after_the_reset() {
    let (mut world, mut rx) = html_world(50);
    let ende = npc_here(&mut world, 33357);
    reset_daily(&mut world, Q483);
    drain(&mut rx);
    talk(&mut world, ende, Q483);
    let html = any_html(&mut rx);
    assert!(html.contains("strong fighter"), "{html}");
    assert_eq!(
        quest_state(&world, PLAYER, Q483),
        Some(model::quest::state::CREATED)
    );
}

/// 762: the offer after the daily reset reads the start conditions: at 71
/// the wizard refuses.
#[test]
fn a_q00762_offer_after_the_reset_checks_the_level() {
    let (mut world, mut rx) = html_world(71);
    let wizard = npc_here(&mut world, 31522);
    reset_daily(&mut world, Q762);
    drain(&mut rx);
    talk(&mut world, wizard, Q762);
    let html = any_html(&mut rx);
    assert!(html.contains("On second thought"), "{html}");
}

/// 744: Flutter's reward button pays at Flutter only.
#[test]
fn a_q00744_flutter_pays_at_flutter_only() {
    let (mut world, _rx) = ti_world(42);
    let enron = npc_here(&mut world, 33860);
    let flutter = npc_here(&mut world, 30677);
    give_quest(&mut world, PLAYER, Q744, "3");
    event(
        &mut world,
        enron,
        Q744,
        "head_blacksmith_flutter_q0744_03.htm",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q744), Some(3));
    event(
        &mut world,
        flutter,
        Q744,
        "head_blacksmith_flutter_q0744_03.htm",
    );
    assert_eq!(quest_state(&world, PLAYER, Q744), None, "repeatable, gone");
}
