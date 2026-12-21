//! Levels 82–84: the Monastery of Silence (270, 457, 464, 10288), Tunatun's
//! Home Security (278), the Lost Soldiers (452) and Zaken (10418).

use super::ai_others_tests::says;
use super::level_80_tests::{kill_until, new_day};
use super::level_81_tests::created;
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;
use crate::model::components::space::Position;

const ADENA: i32 = 57;
const Q10288: &str = "Q10288_SecretMission";
const Q270: &str = "Q00270_TheOneWhoEndsSilence";

/// Dominic's letter by Aquilani to Greymore, who then trades rags. F176:
/// one letter, and 270 only after 10288.
#[test]
fn q10288_and_q270_greymore() {
    let (mut world, _rx) = ti_world(81);
    let dominic = npc_here(&mut world, 31350);
    let aquilani = npc_here(&mut world, 32780);
    let greymore = npc_here(&mut world, 32757);
    created(&mut world, Q10288);
    event(&mut world, dominic, Q10288, "31350-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10288), Some(0), "F176: 82");
    set_level(&mut world, PLAYER, 82);
    created(&mut world, Q270);
    event(&mut world, greymore, Q270, "32757-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q270), Some(0), "10288 first");

    talk(&mut world, dominic, Q10288);
    event(&mut world, dominic, Q10288, "31350-05.htm");
    event(&mut world, dominic, Q10288, "31350-05.htm");
    assert_eq!(item_count(&world, PLAYER, 15529), 1, "F176: one letter");
    talk(&mut world, aquilani, Q10288);
    event(&mut world, aquilani, Q10288, "32780-03.html");
    talk(&mut world, greymore, Q10288);
    event(&mut world, greymore, Q10288, "32757-03.html");
    assert!(quest_completed(&world, PLAYER, Q10288));

    set_level(&mut world, PLAYER, 82);
    talk(&mut world, greymore, Q270);
    event(&mut world, greymore, Q270, "32757-04.html");
    kill(&mut world, 22800);
    assert!(item_count(&world, PLAYER, 15526) >= 1, "at least one");
    let rags = item_count(&world, PLAYER, 15526);
    give_item(&mut world, PLAYER, 9_000_001, 15526, 300 - rags);
    event(&mut world, greymore, Q270, "rags400");
    assert_eq!(item_count(&world, PLAYER, 15526), 300, "not enough");
    world.force_rolls([0, 8, 0]); // first recipe, last piece, first scroll
    event(&mut world, greymore, Q270, "rags300");
    assert_eq!(item_count(&world, PLAYER, 15526), 0);
    for item in [10373, 10405, 5593] {
        assert_eq!(item_count(&world, PLAYER, item), 1, "{item}");
    }
    event(&mut world, greymore, Q270, "exit1");
    assert_eq!(quest_cond(&world, PLAYER, Q270), None, "repeatable");

    // Aquilani's teleport, for whoever has finished.
    event(&mut world, aquilani, Q10288, "teleport");
    let at = world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((at.x, at.y), (118833, -80589));
}

const Q278: &str = "Q00278_HomeSecurity";

/// 300 manes for Tunatun. F206: the reward button waits for them.
#[test]
fn q278_home_security() {
    let (mut world, _rx) = ti_world(82);
    let tunatun = npc_here(&mut world, 31537);
    talk(&mut world, tunatun, Q278);
    event(&mut world, tunatun, Q278, "31537-04.htm");
    event(&mut world, tunatun, Q278, "31537-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q278), Some(1), "F206");
    kill_until(&mut world, Q278, 18905, 1);
    assert_eq!(item_count(&world, PLAYER, 15531), 300);
    world.force_rolls([54]);
    event(&mut world, tunatun, Q278, "31537-07.html");
    assert_eq!(item_count(&world, PLAYER, 960), 10);
    assert_eq!(item_count(&world, PLAYER, 15531), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q278), None, "repeatable");
}

const Q452: &str = "Q00452_FindingtheLostSoldiers";

/// F206: a corpse with no tag sends the player to another one.
#[test]
fn q452_finding_the_lost_soldiers() {
    let (mut world, _rx) = ti_world(84);
    let jakan = npc_here(&mut world, 32773);
    talk(&mut world, jakan, Q452);
    event(&mut world, jakan, Q452, "32773-3.htm");
    for (roll, cond, tags) in [(5, 1, 0), (4, 2, 1)] {
        let corpse = npc_here(&mut world, 32769);
        talk(&mut world, corpse, Q452);
        world.force_rolls([roll]);
        event(&mut world, corpse, Q452, "corpse-2.html");
        assert_eq!(quest_cond(&world, PLAYER, Q452), Some(cond), "roll {roll}");
        assert_eq!(item_count(&world, PLAYER, 15513), tags);
        assert_eq!(npc_count(&mut world, 32769), 0, "the corpse is gone");
    }
    talk(&mut world, jakan, Q452);
    assert!(quest_completed(&world, PLAYER, Q452));
    assert_eq!(item_count(&world, PLAYER, ADENA), 95200);
}

const Q457: &str = "Q00457_LostAndFound";
const GUMIEL: i32 = 32759;

fn strand(world: &mut World, dx: i32) {
    world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap()
        .x += dx;
}

fn start_escort(world: &mut World, gumiel: i32) {
    talk(world, gumiel, Q457);
    event(world, gumiel, Q457, "32759-06.html");
    assert_eq!(quest_cond(world, PLAYER, Q457), Some(1));
}

/// F206: the monks leave Gumiel to a player who never had the quest. He
/// follows them to the exit, and pays there.
#[test]
fn q457_gumiel_is_led_out() {
    let (mut world, mut rx) = ti_world(82);
    for _ in 0..3000 {
        if npc_count(&mut world, GUMIEL) > 0 {
            break;
        }
        kill(&mut world, 22789);
    }
    assert_eq!(npc_count(&mut world, GUMIEL), 1, "F206: for a newcomer");
    let gumiel = npc_here(&mut world, GUMIEL);
    start_escort(&mut world, gumiel);
    drain(&mut rx);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(31_000));
    assert!(
        says(&drain(&mut rx), 60023),
        "F206: his small talk is heard"
    );
    assert_eq!(quest_cond(&world, PLAYER, Q457), Some(1), "still lost");
    npc_here(&mut world, 32764);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(5_000));
    assert!(quest_completed(&world, PLAYER, Q457));
    assert_eq!(item_count(&world, PLAYER, 15716), 1);
    assert_eq!(npc_count(&mut world, GUMIEL), 1, "he left; the other waits");
}

/// Three seconds a thousand away lose Gumiel, and so does a logout; either
/// way he is free for the next player.
#[test]
fn q457_gumiel_is_lost() {
    let (mut world, _rx) = ti_world(82);
    let gumiel = npc_here(&mut world, GUMIEL);
    start_escort(&mut world, gumiel);
    strand(&mut world, 2000);
    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(6_000));
    assert!(quest_completed(&world, PLAYER, Q457));
    assert_eq!(item_count(&world, PLAYER, 15716), 0);

    let gumiel = npc_here(&mut world, GUMIEL);
    strand(&mut world, -2000);
    new_day(&mut world, Q457);
    start_escort(&mut world, gumiel);
    game_loop::quests::dispatch::notify_login(&mut world, 1, PLAYER);
    assert!(quest_completed(&world, PLAYER, Q457), "F206: logout");
    new_day(&mut world, Q457);
    start_escort(&mut world, gumiel);
}

const Q464: &str = "Q00464_Oath";
const BOX_OID: i32 = 9_000_010;

/// The strongbox's page starts the quest; only the friend Sophia names pays
/// (F206).
#[test]
fn q464_oath() {
    let (mut world, _rx) = ti_world(81);
    let sophia = npc_here(&mut world, 32596);
    let holly = npc_here(&mut world, 30839);
    let tobias = npc_here(&mut world, 30297);
    let open = |world: &mut World| {
        handle_request_bypass_to_server(
            world,
            1,
            &bypass_body(&format!("item_{BOX_OID}_Script {Q464}")),
        );
    };
    set_level(&mut world, PLAYER, 82);
    open(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q464), None, "no box");
    give_item(&mut world, PLAYER, BOX_OID, 15537, 1);
    set_level(&mut world, PLAYER, 81);
    open(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q464), Some(0), "82 first");
    set_level(&mut world, PLAYER, 82);
    open(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q464), Some(1));
    assert_eq!(item_count(&world, PLAYER, 15537), 0);

    talk(&mut world, sophia, Q464);
    world.force_rolls([1]); // Holly
    event(&mut world, sophia, Q464, "32596-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q464), Some(3));
    talk(&mut world, tobias, Q464);
    event(&mut world, tobias, Q464, "end_quest");
    assert!(!quest_completed(&world, PLAYER, Q464), "F206: not Tobias");
    talk(&mut world, holly, Q464);
    event(&mut world, holly, Q464, "end_quest");
    assert!(quest_completed(&world, PLAYER, Q464));
    assert_eq!(item_count(&world, PLAYER, ADENA), 52599);
}

const Q10418: &str = "Q10418_TheImmortalPirateKing";

/// F206: Jeronin pays once, for a dead Zaken.
#[test]
fn q10418_the_immortal_pirate_king() {
    let (mut world, _rx) = ti_world(83);
    let jeronin = npc_here(&mut world, 30121);
    talk(&mut world, jeronin, Q10418);
    event(&mut world, jeronin, Q10418, "30121-04.htm");
    event(&mut world, jeronin, Q10418, "30121-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10418), Some(1), "F206");
    kill(&mut world, 29181);
    assert_eq!(quest_cond(&world, PLAYER, Q10418), Some(2));
    for _ in 0..2 {
        event(&mut world, jeronin, Q10418, "30121-07.html");
    }
    assert!(quest_completed(&world, PLAYER, Q10418));
    assert_eq!(item_count(&world, PLAYER, ADENA), 359064, "F206: once");
}
