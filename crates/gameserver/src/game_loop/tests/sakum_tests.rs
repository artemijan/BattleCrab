//! The Sakum line (10332–10337): Kakai and Bathis, Windmill Hill, the Ruins
//! of Agony, Kanilov, and Sakum's Impact.

use super::talking_island_tests::{PLAYER, complete, event, kill, npc_here, talk, ti_world};
use super::*;
use crate::game_loop::quests;
use crate::model::components::space::InMovie;

const Q10331: &str = "Q10331_StartOfFate";
const Q10332: &str = "Q10332_ToughRoad";
const Q10333: &str = "Q10333_DisappearedSakum";
const Q10334: &str = "Q10334_ReportingTheStatusOfTheWindmillHill";
const Q10335: &str = "Q10335_RequestToFindSakum";
const Q10336: &str = "Q10336_DividedSakumKanilov";
const Q10337: &str = "Q10337_SakumsImpact";

const KAKAI: i32 = 30565;
const BATHIS: i32 = 30332;
const VENT: i32 = 33176;
const SCHUNAIN: i32 = 33508;
const KALLESIN: i32 = 33177;
const ZENATH: i32 = 33509;
const GUILDSMAN: i32 = 31795;
const SILVAN: i32 = 33178;
const LEF: i32 = 33510;

const ERTHEIA: i32 = 6;
const ERTHEIA_FIGHTER: i32 = 182;

/// The first walk into zone 12016 after Start of Fate plays the movie once
/// and, 11 s on, Kakai's call; Kakai to Bathis finishes the quest and clears
/// the movie flag.
#[test]
fn q10332_movie_once_then_kakai_to_bathis() {
    let (mut world, mut rx) = ti_world(20);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12016);
    assert!(
        !world.objects.has_component::<InMovie>(&PLAYER),
        "no movie before Start of Fate"
    );
    complete(&mut world, Q10331);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12016);
    assert!(
        world.objects.has_component::<InMovie>(&PLAYER),
        "the movie plays"
    );
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "Q10332_MOVIE"),
        Some("true")
    );
    world.objects.remove_component::<InMovie>(&PLAYER);
    quests::dispatch::notify_enter_zone(&mut world, PLAYER, 12016);
    assert!(
        !world.objects.has_component::<InMovie>(&PLAYER),
        "only once"
    );
    drain(&mut rx);
    advance_ticks(&mut world, 111);
    assert!(
        find_ex_opcode(&mut rx, server_packets::opcodes::EX_SHOW_SCREEN_MESSAGE).is_some(),
        "Kakai is calling"
    );

    let kakai = npc_here(&mut world, KAKAI);
    let bathis = npc_here(&mut world, BATHIS);
    talk(&mut world, kakai, Q10332);
    event(&mut world, kakai, Q10332, "30565-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10332), Some(1));
    event(&mut world, bathis, Q10332, "30332-03.html");
    assert!(quest_completed(&world, PLAYER, Q10332));
    assert_eq!(
        game_loop::helpers::player_var(&world, PLAYER, "Q10332_MOVIE"),
        None
    );
}

/// Kakai turns an Ertheia away.
#[test]
fn q10332_not_for_ertheia() {
    let (mut world, mut rx) = ti_world(20);
    set_level_race_class(&mut world, PLAYER, 20, ERTHEIA, ERTHEIA_FIGHTER);
    complete(&mut world, Q10331);
    let kakai = npc_here(&mut world, KAKAI);
    drain(&mut rx);
    talk(&mut world, kakai, Q10332);
    assert!(any_html(&mut rx).contains("wind race"));
    event(&mut world, kakai, Q10332, "30565-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10332), None);
}

/// Seven Lizardmen, five Vaku Orcs and five badges; the extra kills don't
/// count past the cap. Then Schunain's report (10334) goes to Bathis.
#[test]
fn q10333_and_q10334_windmill_hill() {
    let (mut world, mut rx) = ti_world(18);
    let bathis = npc_here(&mut world, BATHIS);
    let vent = npc_here(&mut world, VENT);
    let schunain = npc_here(&mut world, SCHUNAIN);
    talk(&mut world, bathis, Q10333);
    event(&mut world, bathis, Q10333, "30332-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10333), Some(1));
    kill(&mut world, 20030);
    event(&mut world, vent, Q10333, "33176-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10333), Some(2));
    for _ in 0..9 {
        kill(&mut world, 20030);
    }
    for _ in 0..4 {
        kill(&mut world, 20017);
    }
    give_item(&mut world, PLAYER, 990_101, 17583, 5);
    assert_eq!(quest_cond(&world, PLAYER, Q10333), Some(2), "an orc short");
    kill(&mut world, 20017);
    assert_eq!(quest_cond(&world, PLAYER, Q10333), Some(3));
    event(&mut world, schunain, Q10333, "33508-03.html");
    assert!(quest_completed(&world, PLAYER, Q10333));
    assert_eq!(item_count(&world, PLAYER, 17583), 0, "badges taken");

    set_level(&mut world, PLAYER, 22);
    drain(&mut rx);
    talk(&mut world, schunain, Q10334);
    assert!(any_html(&mut rx).contains("Schunain"));
    event(&mut world, schunain, Q10334, "33508-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10334), Some(1));
    event(&mut world, bathis, Q10334, "30332-03.html");
    assert!(quest_completed(&world, PLAYER, Q10334));
}

/// Bathis refuses an Ertheia and anyone under 18.
#[test]
fn q10333_gates() {
    let (mut world, mut rx) = ti_world(17);
    let bathis = npc_here(&mut world, BATHIS);
    drain(&mut rx);
    talk(&mut world, bathis, Q10333);
    assert!(any_html(&mut rx).contains("level 18"));
    set_level_race_class(&mut world, PLAYER, 20, ERTHEIA, ERTHEIA_FIGHTER);
    talk(&mut world, bathis, Q10333);
    assert!(any_html(&mut rx).contains("Ertheia classes"));
}

/// The Ruins of Agony: a Zombie Leader counts as a Ruin Zombie. Then
/// Kanilov (10336): Zenath hands over Sakum's Sketch for the Guildsman.
#[test]
fn q10335_and_q10336_ruins_of_agony() {
    let (mut world, _rx) = ti_world(23);
    let bathis = npc_here(&mut world, BATHIS);
    let kallesin = npc_here(&mut world, KALLESIN);
    let zenath = npc_here(&mut world, ZENATH);
    let guildsman = npc_here(&mut world, GUILDSMAN);
    talk(&mut world, bathis, Q10335);
    event(&mut world, bathis, Q10335, "30332-03.html");
    event(&mut world, kallesin, Q10335, "33177-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10335), Some(2));
    for (npc, n) in [(20035, 10), (20051, 10), (20054, 15), (20026, 7)] {
        for _ in 0..n {
            kill(&mut world, npc);
        }
    }
    for _ in 0..7 {
        kill(&mut world, 20029);
    }
    assert_eq!(
        quest_cond(&world, PLAYER, Q10335),
        Some(2),
        "a zombie short"
    );
    kill(&mut world, 20029);
    assert_eq!(quest_cond(&world, PLAYER, Q10335), Some(3));
    event(&mut world, zenath, Q10335, "33509-04.html");
    assert!(quest_completed(&world, PLAYER, Q10335));

    set_level(&mut world, PLAYER, 27);
    talk(&mut world, zenath, Q10336);
    event(&mut world, zenath, Q10336, "33509-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10336), Some(1));
    kill(&mut world, 27451);
    assert_eq!(quest_cond(&world, PLAYER, Q10336), Some(2));
    event(&mut world, guildsman, Q10336, "31795-06.html");
    assert!(
        !quest_completed(&world, PLAYER, Q10336),
        "not before Zenath"
    );
    talk(&mut world, zenath, Q10336);
    assert_eq!(quest_cond(&world, PLAYER, Q10336), Some(3));
    assert_eq!(item_count(&world, PLAYER, 17584), 1, "Sakum's Sketch");
    event(&mut world, guildsman, Q10336, "31795-06.html");
    assert!(quest_completed(&world, PLAYER, Q10336));
    assert_eq!(item_count(&world, PLAYER, 17584), 0);
}

/// Silvan's hunt: either imp, either bat. Under level 28 the Guildsman says
/// nothing of the quest.
#[test]
fn q10337_sakums_impact() {
    let (mut world, mut rx) = ti_world(27);
    let guildsman = npc_here(&mut world, GUILDSMAN);
    let silvan = npc_here(&mut world, SILVAN);
    let lef = npc_here(&mut world, LEF);
    drain(&mut rx);
    talk(&mut world, guildsman, Q10337);
    assert_eq!(any_html(&mut rx), "", "no page under level 28");

    set_level(&mut world, PLAYER, 28);
    talk(&mut world, guildsman, Q10337);
    event(&mut world, guildsman, Q10337, "31795-03.html");
    event(&mut world, silvan, Q10337, "33178-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10337), Some(2));
    for (npc, n) in [
        (23022, 15),
        (20506, 10),
        (20507, 10),
        (20411, 12),
        (23023, 12),
    ] {
        for _ in 0..n {
            kill(&mut world, npc);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10337), Some(2), "a bat short");
    kill(&mut world, 23023);
    assert_eq!(quest_cond(&world, PLAYER, Q10337), Some(3));
    event(&mut world, lef, Q10337, "33510-04.html");
    assert!(quest_completed(&world, PLAYER, Q10337));
}
