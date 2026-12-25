//! Penny's basic missions for the Adventure Guild (561–563) and the dailies
//! they want (580–584).

use super::hunters_guild_tests::{MATE, mate_on};
use super::level_80_tests::new_day;
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::*;
use data::model::components::space::Position;

pub(super) const PENNY: i32 = 34413;
const LAPATHIA: i32 = 34414;
const VOLLODOS: i32 = 30137;
const HADEL: i32 = 33344;
pub(super) const ADEN_SCROLL: i32 = 48413;
const SWAMPLAND_SCROLL: i32 = 39494;

const Q561: &str = "Q00561_BasicMissionHarnakUndergroundRuins";
const Q562: &str = "Q00562_BasicMissionAltarOfEvil";
const Q563: &str = "Q00563_BasicMissionBloodySwampland";
const Q580: &str = "Q00580_BeyondTheMemories";
const Q581: &str = "Q00581_ThePurificationRitual";
const Q582: &str = "Q00582_WashBloodWithBlood";
const Q583: &str = "Q00583_MeaningOfSurvival";
const Q584: &str = "Q00584_NeverSayGoodBye";

pub(super) fn guild_points(world: &World) -> i32 {
    game_loop::helpers::player_var_int(world, PLAYER, "ADVENTURE_GUILD", 0)
}

/// The page `quest` answers a talk with.
pub(super) fn page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc: i32,
    quest: &str,
) -> String {
    drain(rx);
    talk(world, npc, quest);
    any_html(rx)
}

/// The player's level now. `set_level` leaves the exp behind, so the first
/// reward would work the level out again from next to nothing.
fn level(world: &World) -> i32 {
    world
        .objects
        .get_component::<model::Player>(&PLAYER)
        .unwrap()
        .level
}

/// Runs 580 to its reward.
fn beyond_the_memories(world: &mut World, hadel: i32) {
    let before = level(world);
    talk(world, hadel, Q580);
    event(world, hadel, Q580, "33344-04.htm");
    assert_eq!(quest_cond(world, PLAYER, Q580), Some(1));
    for _ in 0..199 {
        kill(world, 22931);
    }
    assert_eq!(quest_cond(world, PLAYER, Q580), Some(1), "199 are not 200");
    event(world, hadel, Q580, "33344-06.html");
    assert_eq!(quest_cond(world, PLAYER, Q580), Some(1));
    kill(world, 23350);
    assert_eq!(quest_cond(world, PLAYER, Q580), Some(2));
    event(world, hadel, Q580, "33344-06.html");
    assert!(quest_completed(world, PLAYER, Q580));
    set_level(world, PLAYER, before);
}

/// Runs one of 581–584 to its reward.
fn swampland_daily(world: &mut World, npc: i32, npc_id: i32, quest: &str, monsters: &[i32]) {
    let before = level(world);
    talk(world, npc, quest);
    event(world, npc, quest, &format!("{npc_id}-03.htm"));
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1), "{quest}");
    for i in 0..99 {
        kill(world, monsters[i % monsters.len()]);
    }
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1), "{quest}");
    kill(world, monsters[0]);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2), "{quest}");
    event(world, npc, quest, &format!("{npc_id}-05.html"));
    assert!(quest_completed(world, PLAYER, quest), "{quest}");
    set_level(world, PLAYER, before);
}

/// 561 the long way: Elisa, Milia, Hadel, 580 and the scroll home. F212:
/// each step's button works at its step, and the reward at the end only.
#[test]
fn q561_by_the_gatekeepers() {
    let (mut world, mut rx) = ti_world(84);
    let penny = npc_here(&mut world, PENNY);
    let elisa = npc_here(&mut world, 30848);
    let milia = npc_here(&mut world, 30006);
    let hadel = npc_here(&mut world, HADEL);
    talk(&mut world, penny, Q561);
    event(&mut world, penny, Q561, "34413-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q561), Some(1), "85 to 87");
    set_level(&mut world, PLAYER, 88);
    talk(&mut world, penny, Q561);
    event(&mut world, penny, Q561, "34413-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q561), Some(1), "85 to 87");
    set_level(&mut world, PLAYER, 87);
    talk(&mut world, penny, Q561);
    event(&mut world, penny, Q561, "34413-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(1));

    drain(&mut rx);
    event(&mut world, penny, Q561, "34413-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(2));
    let pkts = drain(&mut rx);
    let help = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::TUTORIAL_SHOW_HTML)
        .expect("the factions help page");
    assert_eq!(help[1..5], 2i32.to_le_bytes(), "the large window");
    assert!(page(&mut world, &mut rx, penny, Q561).contains("Gatekeeper Elisa"));
    event(&mut world, milia, Q561, "30006-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(2), "Elisa first");
    event(&mut world, elisa, Q561, "30848-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(3));
    event(&mut world, penny, Q561, "34413-07.html");
    assert_eq!(guild_points(&world), 0, "nothing done yet");
    event(&mut world, milia, Q561, "30006-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(4));

    talk(&mut world, hadel, Q561);
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(5));
    assert!(page(&mut world, &mut rx, hadel, Q561).contains("Beyond the Memories"));
    assert!(!page(&mut world, &mut rx, penny, Q561).contains("34413-07.html"));
    event(&mut world, penny, Q561, "34413-07.html");
    assert_eq!(guild_points(&world), 0);
    beyond_the_memories(&mut world, hadel);
    talk(&mut world, hadel, Q561);
    assert_eq!(quest_cond(&world, PLAYER, Q561), Some(7));
    talk(&mut world, hadel, Q561);
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 1);
    event(&mut world, penny, Q561, "34413-07.html");
    assert!(quest_completed(&world, PLAYER, Q561));
    assert_eq!(guild_points(&world), 100);
    assert_eq!(item_count(&world, PLAYER, 39496), 1);
}

/// 561 straight to Hadel on the next day: yesterday's 580 does not count
/// (F212), today's does, without another word with Hadel.
#[test]
fn q561_next_day() {
    let (mut world, mut rx) = ti_world(85);
    let penny = npc_here(&mut world, PENNY);
    let hadel = npc_here(&mut world, HADEL);
    talk(&mut world, hadel, Q580);
    event(&mut world, hadel, Q580, "33344-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q580), Some(1), "Penny's first");
    for points in [100, 200] {
        talk(&mut world, penny, Q561);
        event(&mut world, penny, Q561, "34413-04.htm");
        event(&mut world, penny, Q561, "34413-05.html");
        assert_eq!(quest_cond(&world, PLAYER, Q561), Some(4));
        talk(&mut world, hadel, Q561);
        talk(&mut world, hadel, Q561);
        assert_eq!(quest_cond(&world, PLAYER, Q561), Some(5));
        beyond_the_memories(&mut world, hadel);
        assert!(page(&mut world, &mut rx, penny, Q561).contains("34413-07.html"));
        event(&mut world, penny, Q561, "34413-07.html");
        assert_eq!(guild_points(&world), points);
        talk(&mut world, penny, Q561);
        event(&mut world, penny, Q561, "34413-04.htm");
        assert!(quest_completed(&world, PLAYER, Q561), "once a day");
        set_level(&mut world, PLAYER, 85);
        new_day(&mut world, Q561);
        new_day(&mut world, Q580);
    }
}

/// 580's door into the ruins is for who has the quest, and a kill of the
/// party's goes to a member who still hunts (F212).
#[test]
fn q580_door_and_party() {
    let (mut world, _rx) = ti_world(85);
    let penny = npc_here(&mut world, PENNY);
    let hadel = npc_here(&mut world, HADEL);
    let x = |world: &World| world.objects.get_component::<Position>(&PLAYER).unwrap().x;
    talk(&mut world, penny, Q561);
    event(&mut world, penny, Q561, "34413-04.htm");
    talk(&mut world, hadel, Q580);
    let here = x(&world);
    event(&mut world, hadel, Q580, "gotoharnak");
    assert_eq!(x(&world), here, "not yet");
    mate_on(&mut world, Q580, 2, 100);
    event(&mut world, hadel, Q580, "33344-04.htm");
    for _ in 0..200 {
        kill(&mut world, 22938);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q580), Some(2), "all 200 count");
    assert_eq!(quest_cond(&world, MATE, Q580), Some(2));
    event(&mut world, hadel, Q580, "gotoharnak");
    assert_eq!(x(&world), -114_700);
}

/// 562 the long way, with Lapathia's two quests. F212: one scroll however
/// often her page is opened, using it takes no more than it, and neither
/// she nor the teleport device sets the quest back.
#[test]
fn q562_altar_of_evil() {
    let (mut world, mut rx) = ti_world(85);
    let penny = npc_here(&mut world, PENNY);
    let elisa = npc_here(&mut world, 30848);
    let bella = npc_here(&mut world, 30256);
    let device = npc_here(&mut world, 30134);
    let lapathia = npc_here(&mut world, LAPATHIA);
    talk(&mut world, penny, Q562);
    event(&mut world, penny, Q562, "34413-04.htm");
    event(&mut world, penny, Q562, "34413-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(2));
    assert!(page(&mut world, &mut rx, penny, Q562).contains("Gatekeeper Elise"));
    talk(&mut world, device, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(2), "in order");
    event(&mut world, elisa, Q562, "30848-02.html");
    event(&mut world, bella, Q562, "30256-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(4));
    talk(&mut world, device, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(5));
    talk(&mut world, lapathia, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(6));

    talk(&mut world, lapathia, Q582);
    event(&mut world, lapathia, Q582, "34414-03.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q582), Some(1), "581 first");
    let rite = [23174, 23175, 23177, 23179];
    swampland_daily(&mut world, lapathia, LAPATHIA, Q581, &rite);
    talk(&mut world, lapathia, Q562);
    event(&mut world, penny, Q562, "34413-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(6), "both of them");
    let blood = [23176, 23178, 23180, 23179];
    swampland_daily(&mut world, lapathia, LAPATHIA, Q582, &blood);
    talk(&mut world, lapathia, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(7));

    give_item(&mut world, PLAYER, 990_001, ADEN_SCROLL, 3);
    event(&mut world, lapathia, Q562, "34414-04.html");
    event(&mut world, lapathia, Q562, "34414-04.html");
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 4, "one scroll");
    talk(&mut world, device, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(7));
    event(&mut world, lapathia, Q562, "usescroll");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(8));
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 3, "hers only");
    assert_eq!(
        world.objects.get_component::<Position>(&PLAYER).unwrap().x,
        146_632
    );
    let penny =
        game_loop::npc::spawn::spawn_npc_at(&mut world, PENNY, 146_682, 26_760, -2213, 0).unwrap();
    talk(&mut world, penny, Q562);
    event(&mut world, penny, Q562, "34413-07.html");
    assert!(quest_completed(&world, PLAYER, Q562));
    assert_eq!(guild_points(&world), 200);
    assert_eq!(item_count(&world, PLAYER, SWAMPLAND_SCROLL), 1);
}

/// 563 with Vollodos's two quests; yesterday's do not count (F212).
#[test]
fn q563_bloody_swampland() {
    let (mut world, mut rx) = ti_world(85);
    let penny = npc_here(&mut world, PENNY);
    let vollodos = npc_here(&mut world, VOLLODOS);
    talk(&mut world, penny, Q563);
    event(&mut world, penny, Q563, "34413-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q563), Some(1), "86 first");
    set_level(&mut world, PLAYER, 86);
    let survival = [23162, 23163, 23166, 23167, 23171];
    let goodbye = [23164, 23168, 23169, 23170, 23172];
    swampland_daily(&mut world, vollodos, VOLLODOS, Q583, &survival);
    swampland_daily(&mut world, vollodos, VOLLODOS, Q584, &goodbye);
    new_day(&mut world, Q583);
    new_day(&mut world, Q584);

    talk(&mut world, penny, Q563);
    event(&mut world, penny, Q563, "34413-04.htm");
    talk(&mut world, vollodos, Q563);
    talk(&mut world, vollodos, Q563);
    assert_eq!(quest_cond(&world, PLAYER, Q563), Some(2), "yesterday's");
    event(&mut world, penny, Q563, "34413-06.html");
    assert_eq!(guild_points(&world), 0);
    assert!(!page(&mut world, &mut rx, penny, Q563).contains("34413-06.html"));
    swampland_daily(&mut world, vollodos, VOLLODOS, Q583, &survival);
    talk(&mut world, vollodos, Q563);
    assert_eq!(quest_cond(&world, PLAYER, Q563), Some(2), "both of them");
    swampland_daily(&mut world, vollodos, VOLLODOS, Q584, &goodbye);
    talk(&mut world, vollodos, Q563);
    assert_eq!(quest_cond(&world, PLAYER, Q563), Some(3));
    assert!(page(&mut world, &mut rx, penny, Q563).contains("34413-06.html"));
    event(&mut world, penny, Q563, "34413-06.html");
    assert!(quest_completed(&world, PLAYER, Q563));
    assert_eq!(guild_points(&world), 220);
}

/// 581's window counts trophies and kills, its last page depends on Penny's
/// mission, and its other button answers (F212). A finished mate is passed
/// over.
#[test]
fn q581_window_and_pages() {
    let (mut world, mut rx) = ti_world(96);
    let lapathia = npc_here(&mut world, LAPATHIA);
    talk(&mut world, lapathia, Q581);
    event(&mut world, lapathia, Q581, "34414-03.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q581), Some(1), "85 to 95");
    set_level(&mut world, PLAYER, 95);
    talk(&mut world, lapathia, Q581);
    event(&mut world, lapathia, Q581, "34414-03.htm");
    mate_on(&mut world, Q581, 2, 100);
    for _ in 0..3 {
        kill(&mut world, 23174);
    }
    let script = world.quests.by_name(Q581).unwrap().clone();
    let mut ctx = game_loop::quests::QuestCtx::outside_event(&mut world, 1, PLAYER, script.clone());
    assert_eq!(
        script.npc_log_list(&mut ctx),
        [(58102, true, 3), (58104, true, 3)]
    );
    event(&mut world, lapathia, Q581, "34414-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q581), Some(1));
    for _ in 0..97 {
        kill(&mut world, 23174);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q581), Some(2));
    assert!(page(&mut world, &mut rx, lapathia, Q581).contains("34414-07.html"));
    event(&mut world, lapathia, Q581, "34414-07.html");
    assert!(any_html(&mut rx).contains("wise decision"));
    set_level(&mut world, PLAYER, 85);
    let penny = npc_here(&mut world, PENNY);
    talk(&mut world, penny, Q562);
    event(&mut world, penny, Q562, "34413-04.htm");
    assert!(!page(&mut world, &mut rx, lapathia, Q581).contains("34414-07.html"));
}

/// `Teleporter.getHtmlPath`: while 562 is at one of a gatekeeper's conds
/// (Elisa 2 and 4, Bella 3, the teleport device 4) her landing page is the
/// mission's, and her own at every other step.
#[test]
fn q562_gatekeepers_recommend_the_mission() {
    use crate::game_loop::npc::teleporter::quest_recommendation_page;
    let (mut world, mut rx) = ti_world(85);
    world.data.root = data::DIST_GAME.to_string();
    let penny = npc_here(&mut world, PENNY);
    let elisa = npc_here(&mut world, 30848);
    let bella = npc_here(&mut world, 30256);
    let device = npc_here(&mut world, 30134);
    assert_eq!(quest_recommendation_page(&world, 30256, PLAYER), None);

    talk(&mut world, penny, Q562);
    event(&mut world, penny, Q562, "34413-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(1));
    for gatekeeper in [30848, 30256, 30134] {
        assert_eq!(quest_recommendation_page(&world, gatekeeper, PLAYER), None);
    }

    event(&mut world, penny, Q562, "34413-09.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(2));
    assert_eq!(
        quest_recommendation_page(&world, 30848, PLAYER),
        Some("30848-Q561-Q562")
    );
    assert_eq!(quest_recommendation_page(&world, 30256, PLAYER), None);
    drain(&mut rx);
    show_chat_window(&mut world, 1, bella, 0);
    let own = served_html(&mut rx).unwrap_or_default();
    assert!(own.contains("showTeleports"), "her own page: {own}");

    event(&mut world, elisa, Q562, "30848-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(3));
    assert_eq!(quest_recommendation_page(&world, 30848, PLAYER), None);
    assert_eq!(
        quest_recommendation_page(&world, 30256, PLAYER),
        Some("30256-Q562")
    );
    assert_eq!(quest_recommendation_page(&world, 30134, PLAYER), None);
    drain(&mut rx);
    show_chat_window(&mut world, 1, bella, 0);
    let recommended = served_html(&mut rx).unwrap_or_default();
    assert!(
        recommended.contains("teleporter/30256-Q562-1.htm"),
        "the mission's page: {recommended}"
    );

    event(&mut world, bella, Q562, "30256-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(4));
    assert_eq!(quest_recommendation_page(&world, 30256, PLAYER), None);
    assert_eq!(
        quest_recommendation_page(&world, 30848, PLAYER),
        Some("30848-Q561-Q562")
    );
    assert_eq!(
        quest_recommendation_page(&world, 30134, PLAYER),
        Some("30134-Q562")
    );
    drain(&mut rx);
    show_chat_window(&mut world, 1, device, 0);
    let recommended = served_html(&mut rx).unwrap_or_default();
    assert!(
        recommended.contains("teleporter/30134-Q562-1.htm"),
        "the mission's page: {recommended}"
    );

    talk(&mut world, device, Q562);
    assert_eq!(quest_cond(&world, PLAYER, Q562), Some(5));
    for gatekeeper in [30848, 30256, 30134] {
        assert_eq!(quest_recommendation_page(&world, gatekeeper, PLAYER), None);
    }
}

/// With the trophies in hand early, the hundred kills are still owed.
#[test]
fn q583_wants_the_kills_too() {
    let (mut world, _rx) = ti_world(86);
    let vollodos = npc_here(&mut world, VOLLODOS);
    talk(&mut world, vollodos, Q583);
    event(&mut world, vollodos, Q583, "30137-03.htm");
    give_item(&mut world, PLAYER, 990_001, 48379, 100);
    for _ in 0..99 {
        kill(&mut world, 23162);
    }
    event(&mut world, vollodos, Q583, "30137-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q583), Some(1));
    kill(&mut world, 23162);
    assert_eq!(quest_cond(&world, PLAYER, Q583), Some(2));
    event(&mut world, vollodos, Q583, "30137-05.html");
    assert!(quest_completed(&world, PLAYER, Q583));
    assert_eq!(item_count(&world, PLAYER, 48379), 0);
}
