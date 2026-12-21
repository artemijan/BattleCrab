//! Levels 81–82: Kahman's Queen Shyeed (146), Kintaijin's Stakato Nest
//! hunts (240, 310) and Freya's soul cloak (10502).

use super::level_80_tests::kill_until;
use super::talking_island_tests::{PLAYER, complete, event, kill, npc_here, talk, ti_world};
use super::*;

/// A quest state left CREATED, as by an earlier talk while eligible: the
/// start button then reaches the script's own checks.
pub(super) fn created(world: &mut World, quest: &str) {
    let qs = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::CREATED;
}

const Q146: &str = "Q00146_TheZeroHour";

/// Kahman wants 109 first; Queen Shyeed's fang pays a supply box. F176:
/// the start button does nothing before 109.
#[test]
fn q146_the_zero_hour() {
    let (mut world, _rx) = ti_world(81);
    let kahman = npc_here(&mut world, 31554);
    created(&mut world, Q146);
    event(&mut world, kahman, Q146, "31554-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q146), Some(0), "F176: 109 first");
    complete(&mut world, "Q00109_InSearchOfTheNest");
    talk(&mut world, kahman, Q146);
    event(&mut world, kahman, Q146, "31554-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q146), Some(1));
    kill(&mut world, 25671);
    assert_eq!(quest_cond(&world, PLAYER, Q146), Some(2));
    assert_eq!(item_count(&world, PLAYER, 14859), 1);
    talk(&mut world, kahman, Q146);
    assert!(quest_completed(&world, PLAYER, Q146));
    assert_eq!(item_count(&world, PLAYER, 14849), 1);
    assert_eq!(item_count(&world, PLAYER, 14859), 0);
}

const Q240: &str = "Q00240_ImTheOnlyOneYouCanTrust";
const Q310: &str = "Q00310_OnlyWhatRemains";

/// 25 fangs for Kintaijin open 310, whose 500 Dirty Beads buy an
/// accelerator and a jewel, again and again. F176: 310's start button
/// does nothing before 240.
#[test]
fn q240_and_q310_stakato_nest() {
    let (mut world, _rx) = ti_world(81);
    let kintaijin = npc_here(&mut world, 32640);
    created(&mut world, Q310);
    event(&mut world, kintaijin, Q310, "32640-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q310), Some(0), "F176: 240 first");

    talk(&mut world, kintaijin, Q240);
    event(&mut world, kintaijin, Q240, "32640-3.htm");
    for _ in 0..24 {
        kill(&mut world, 22617);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q240), Some(1));
    kill(&mut world, 22633);
    assert_eq!(quest_cond(&world, PLAYER, Q240), Some(2));
    talk(&mut world, kintaijin, Q240);
    assert!(quest_completed(&world, PLAYER, Q240));
    assert_eq!(item_count(&world, PLAYER, 14879), 0);
    set_level(&mut world, PLAYER, 81);

    talk(&mut world, kintaijin, Q310);
    event(&mut world, kintaijin, Q310, "32640-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q310), Some(1));
    for _ in 0..200 {
        if item_count(&world, PLAYER, 14880) > 0 {
            break;
        }
        kill(&mut world, 22622);
    }
    assert_eq!(item_count(&world, PLAYER, 14880), 1, "a bead dropped");
    give_item(&mut world, PLAYER, 9_000_001, 14880, 499);
    talk(&mut world, kintaijin, Q310);
    assert_eq!(item_count(&world, PLAYER, 14880), 0);
    assert_eq!(item_count(&world, PLAYER, 14832), 1);
    assert_eq!(item_count(&world, PLAYER, 14835), 1);
    assert_eq!(quest_cond(&world, PLAYER, Q310), Some(1), "repeatable");
    event(&mut world, kintaijin, Q310, "32640-quit.html");
    assert_eq!(quest_cond(&world, PLAYER, Q310), None);
}

const Q10502: &str = "Q10502_FreyaEmbroideredSoulCloak";

/// Twenty of Freya's fragments, from either mode, buy her cloak from 82.
#[test]
fn q10502_freya_soul_cloak() {
    let (mut world, _rx) = ti_world(81);
    let olf = npc_here(&mut world, 32612);
    talk(&mut world, olf, Q10502);
    event(&mut world, olf, Q10502, "32612-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10502), Some(0), "82 first");
    set_level(&mut world, PLAYER, 82);
    talk(&mut world, olf, Q10502);
    event(&mut world, olf, Q10502, "32612-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10502), Some(1));
    kill(&mut world, 29180);
    assert!(item_count(&world, PLAYER, 21723) > 0, "hard mode counts");
    kill_until(&mut world, Q10502, 29179, 1);
    assert_eq!(item_count(&world, PLAYER, 21723), 20);
    talk(&mut world, olf, Q10502);
    assert!(quest_completed(&world, PLAYER, Q10502));
    assert_eq!(item_count(&world, PLAYER, 21720), 1);
}
