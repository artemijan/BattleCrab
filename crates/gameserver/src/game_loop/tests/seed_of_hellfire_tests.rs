//! The Seed of Hellfire's dailies (754–756), Sizrak's trade (782) and the
//! second audience with Tauti (10705).

use super::hunters_guild_tests::{MATE, mate_on};
use super::level_74_to_79_tests::kill_until;
use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use data::model::components::social::Quests;

const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const ASSISTANT: i32 = 33676;
const MINION: i32 = 33677;
const FERGASON: i32 = 33681;
const PETRA: i32 = 34959;
const ZAHAKS_PETRA: i32 = 35702;
const Q754: &str = "Q00754_AssistingTheRebelForces";
const Q755: &str = "Q00755_InNeedOfPetras";
const Q756: &str = "Q00756_TopQualityPetra";
const Q782: &str = "Q00782_UtilizeTheDarknessSeedOfHellfire";
const Q10383: &str = "Q10383_FergasonsOffer";
const Q10384: &str = "Q10384_AnAudienceWithTauti";
const Q10705: &str = "Q10705_BottleOfTautisSoul";

/// Five of each, the assistant pays, and the next day it is there again.
#[test]
fn q754_assisting_the_rebel_forces() {
    let (mut world, mut rx) = ti_world(97);
    let [sizrak, assistant] = [SIZRAK, ASSISTANT].map(|n| npc_here(&mut world, n));
    talk(&mut world, sizrak, Q754);
    event(&mut world, sizrak, Q754, "quest_accpted.htm");
    for _ in 0..6 {
        kill(&mut world, 23224);
        kill(&mut world, 23225);
    }
    for _ in 0..4 {
        kill(&mut world, 23226);
    }
    talk(&mut world, assistant, Q754);
    assert_eq!(quest_cond(&world, PLAYER, Q754), Some(1));
    kill(&mut world, 23226);
    assert_eq!(quest_cond(&world, PLAYER, Q754), Some(2));
    talk(&mut world, assistant, Q754);
    assert!(quest_completed(&world, PLAYER, Q754));
    assert_eq!(item_count(&world, PLAYER, 34909), 1);
    assert_eq!(item_count(&world, PLAYER, 35549), 1);
    set_level(&mut world, PLAYER, 97);
    assert!(page(&mut world, &mut rx, sizrak, Q754).contains("Come back tomorrow"));
    new_day(&mut world, Q754);
    assert!(page(&mut world, &mut rx, sizrak, Q754).contains("sofa_sizraku_q0754_03.html"));
    event(&mut world, sizrak, Q754, "quest_accpted.htm");
    kill(&mut world, 23224);
    assert_eq!(quest_cond(&world, PLAYER, Q754), Some(1), "and counts anew");
}

/// Aku's minion takes fifty, and leaves what Sizrak's trade gave.
#[test]
fn q755_in_need_of_petras() {
    let (mut world, mut rx) = ti_world(97);
    let [aku, minion] = [AKU, MINION].map(|n| npc_here(&mut world, n));
    talk(&mut world, aku, Q755);
    event(&mut world, aku, Q755, "sofa_aku_q0755_04.html");
    give_item(&mut world, PLAYER, 990_001, PETRA, 49);
    assert!(page(&mut world, &mut rx, minion, Q755).contains("enough"));
    kill_until(&mut world, Q755, 23229, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q755), Some(2));
    give_item(&mut world, PLAYER, 990_002, PETRA, 7);
    talk(&mut world, minion, Q755);
    assert!(quest_completed(&world, PLAYER, Q755));
    assert_eq!(item_count(&world, PLAYER, PETRA), 7);
    assert_eq!(item_count(&world, PLAYER, 35550), 1);
    set_level(&mut world, PLAYER, 97);
    assert!(page(&mut world, &mut rx, aku, Q755).contains("tomorrow"));
    new_day(&mut world, Q755);
    assert!(page(&mut world, &mut rx, aku, Q755).contains("sofa_aku_q0755_03.html"));
}

/// A Lesser Zahak's petra, one to each of the party, and Aku's Mark for it.
#[test]
fn q756_top_quality_petra() {
    let (mut world, mut rx) = ti_world(97);
    let aku = npc_here(&mut world, AKU);
    mate_on(&mut world, Q755, 1, 100);
    set_level(&mut world, MATE, 97);
    for _ in 0..40 {
        kill(&mut world, 19270);
    }
    assert_eq!(item_count(&world, PLAYER, ZAHAKS_PETRA), 1);
    assert_eq!(item_count(&world, MATE, ZAHAKS_PETRA), 1);

    let click = |world: &mut World| {
        let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
        let petra = inv.first_of_item(ZAHAKS_PETRA).unwrap().object_id;
        items::handle_use_item(world, 1, &use_item_body(petra));
    };
    set_level(&mut world, PLAYER, 96);
    click(&mut world);
    assert_ne!(quest_cond(&world, PLAYER, Q756), Some(1), "level 97");
    set_level(&mut world, PLAYER, 97);
    click(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q756), Some(1));
    assert_eq!(item_count(&world, PLAYER, ZAHAKS_PETRA), 0);
    assert!(page(&mut world, &mut rx, aku, Q756).contains("delightful"));
    event(&mut world, aku, Q756, "sofa_aku_q0756_02.html");
    event(&mut world, aku, Q756, "sofa_aku_q0756_02.html");
    assert!(quest_completed(&world, PLAYER, Q756));
    assert_eq!(item_count(&world, PLAYER, 34910), 1);
    assert_eq!(item_count(&world, PLAYER, 35703), 0);

    set_level(&mut world, PLAYER, 97);
    for _ in 0..40 {
        kill(&mut world, 19270);
    }
    assert_eq!(
        item_count(&world, PLAYER, ZAHAKS_PETRA),
        0,
        "enough for today"
    );
    give_item(&mut world, PLAYER, 990_001, ZAHAKS_PETRA, 1);
    click(&mut world);
    assert!(quest_completed(&world, PLAYER, Q756));
    new_day(&mut world, Q756);
    click(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q756), Some(1));
}

/// Fifty at least, five hundred at most, for the party, again and again.
#[test]
fn q782_utilize_the_darkness() {
    let (mut world, mut rx) = ti_world(97);
    let sizrak = npc_here(&mut world, SIZRAK);
    talk(&mut world, sizrak, Q782);
    event(&mut world, sizrak, Q782, "sofa_sizraku_q0782_04.htm");
    give_item(&mut world, PLAYER, 990_001, 34976, 49);
    event(&mut world, sizrak, Q782, "sofa_sizraku_q0782_08.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q782), Some(1));
    kill_until(&mut world, Q782, 23235, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q782), Some(2));
    give_item(&mut world, PLAYER, 990_002, 34976, 449);
    kill_until(&mut world, Q782, 23213, 2);
    assert_eq!(quest_cond(&world, PLAYER, Q782), Some(3));
    assert_eq!(item_count(&world, PLAYER, 34976), 500);
    event(&mut world, sizrak, Q782, "sofa_sizraku_q0782_08.htm");
    assert_eq!(item_count(&world, PLAYER, PETRA), 100);
    assert_eq!(item_count(&world, PLAYER, 34976), 0);
    set_level(&mut world, PLAYER, 97);
    assert!(page(&mut world, &mut rx, sizrak, Q782).contains("sofa_sizraku_q0782_03.htm"));
}

/// A bottle for another audience, which pays a bottle and no adena.
#[test]
fn q10705_bottle_of_tautis_soul() {
    let (mut world, mut rx) = ti_world(97);
    let fergason = npc_here(&mut world, FERGASON);
    complete(&mut world, Q10383);
    assert!(page(&mut world, &mut rx, fergason, Q10705).contains("An Audience With Tauti"));
    complete(&mut world, Q10384);
    give_item(&mut world, PLAYER, 990_001, 35295, 1);
    assert!(page(&mut world, &mut rx, fergason, Q10705).contains("33681-02.html"));
    drain(&mut rx);
    event(&mut world, fergason, Q10705, "33681-05.html");
    assert!(any_html(&mut rx).contains("33681-06.html"), "F227");
    event(&mut world, fergason, Q10705, "33681-06.html");
    assert!(quest_completed(&world, PLAYER, Q10705));
    assert_eq!(item_count(&world, PLAYER, 35295), 0);
    assert!(!quest_completed(&world, PLAYER, Q10384));

    talk(&mut world, fergason, Q10384);
    event(
        &mut world,
        fergason,
        Q10384,
        "maestro_ferguson_q10384_04.html",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10384), Some(1));
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    let qs = quests.0.get_mut(Q10384).unwrap();
    qs.vars.insert("cond".into(), "3".into());
    let adena = item_count(&world, PLAYER, 57);
    event(
        &mut world,
        fergason,
        Q10384,
        "maestro_ferguson_q10384_11.html",
    );
    assert!(quest_completed(&world, PLAYER, Q10384));
    assert_eq!(item_count(&world, PLAYER, 35295), 1);
    assert_eq!(item_count(&world, PLAYER, 57), adena);
}
