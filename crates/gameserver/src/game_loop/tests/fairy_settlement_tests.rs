//! The Fairy Settlement: Penny's missions 565 and 566 with the four dailies
//! they want, the cocoons, and her boss missions (571–574, 576).

use super::ai_others_tests::first_talk;
use super::hunters_guild_tests::{MATE, mate_on};
use super::level_80_tests::new_day;
use super::penny_missions_tests::{ADEN_SCROLL, PENNY, guild_points, page};
use super::talking_island_tests::{PLAYER, event, kill, npc_here, talk, ti_world};
use super::*;

const CITIZEN: i32 = 32921;
const NERUPA: i32 = 30370;

const Q565: &str = "Q00565_BasicMissionFairySettlementWest";
const Q566: &str = "Q00566_BasicMissionFairySettlementEast";
const Q585: &str = "Q00585_CantGoAgainstTheTime";
const Q586: &str = "Q00586_MutatedCreatures";
const Q773: &str = "Q00773_ToCalmTheFlood";
const Q774: &str = "Q00774_DreamingOfPeace";

fn set_guild_points(world: &mut World, points: i32) {
    game_loop::helpers::set_player_var_int(world, PLAYER, "ADVENTURE_GUILD", points);
}

fn log(world: &mut World, quest: &str) -> Vec<(i32, bool, i32)> {
    let script = world.quests.by_name(quest).unwrap().clone();
    let mut ctx = game_loop::quests::QuestCtx::new_for_test(world, 1, PLAYER, script.clone());
    script.npc_log_list(&mut ctx)
}

/// Runs 585, 586 or 774 to its reward at `level`.
fn daily(world: &mut World, npc: i32, npc_id: i32, quest: &str, monster: i32, needed: i32) {
    let level = world
        .objects
        .get_component::<model::Player>(&PLAYER)
        .unwrap()
        .level;
    talk(world, npc, quest);
    event(world, npc, quest, &format!("{npc_id}-04.htm"));
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1), "{quest}");
    for _ in 1..needed {
        kill(world, monster);
    }
    event(world, npc, quest, &format!("{npc_id}-07.html"));
    assert_eq!(quest_cond(world, PLAYER, quest), Some(1), "{quest}: F213");
    kill(world, monster);
    assert_eq!(quest_cond(world, PLAYER, quest), Some(2), "{quest}");
    event(world, npc, quest, &format!("{npc_id}-07.html"));
    assert!(quest_completed(world, PLAYER, quest), "{quest}");
    set_level(world, PLAYER, level);
}

/// 773: two hundred of each kin, for every member within 1000.
fn calm_the_flood(world: &mut World, citizen: i32) {
    talk(world, citizen, Q773);
    event(world, citizen, Q773, "fairy_civilian_quest_q0773_05.htm");
    assert_eq!(quest_cond(world, PLAYER, Q773), Some(1));
    for _ in 0..201 {
        kill(world, 22884);
    }
    assert_eq!(log(world, Q773), [(19705, false, 200), (19706, false, 0)]);
    for _ in 0..199 {
        kill(world, 22887);
    }
    event(world, citizen, Q773, "fairy_civilian_quest_q0773_10.htm");
    assert_eq!(quest_cond(world, PLAYER, Q773), Some(1));
    kill(world, 22908);
    assert_eq!(quest_cond(world, PLAYER, Q773), Some(2));
    event(world, citizen, Q773, "fairy_civilian_quest_q0773_10.htm");
    assert!(quest_completed(world, PLAYER, Q773));
}

/// 565 by Elisa and Rada, then 585 and 773 for the Fairy Citizen. Amity 3
/// opens it. F213: one scroll, and the pay at the end only.
#[test]
fn q565_fairy_settlement_west() {
    let (mut world, mut rx) = ti_world(88);
    let penny = npc_here(&mut world, PENNY);
    let elisa = npc_here(&mut world, 30848);
    let rada = npc_here(&mut world, 33100);
    let citizen = npc_here(&mut world, CITIZEN);
    set_guild_points(&mut world, 9600);
    talk(&mut world, penny, Q565);
    event(&mut world, penny, Q565, "34413-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q565), Some(1), "amity 3 first");
    set_guild_points(&mut world, 9601);
    talk(&mut world, penny, Q565);
    event(&mut world, penny, Q565, "34413-04.htm");
    event(&mut world, penny, Q565, "34413-09.html");
    event(&mut world, rada, Q565, "33100-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q565), Some(2), "Elisa first");
    event(&mut world, elisa, Q565, "30848-02.html");
    talk(&mut world, rada, Q565);
    event(&mut world, rada, Q565, "33100-03.html");
    assert_eq!(quest_cond(&world, PLAYER, Q565), Some(4));
    event(&mut world, penny, Q565, "34413-07.html");
    assert_eq!(guild_points(&world), 9601);
    talk(&mut world, citizen, Q565);
    assert_eq!(
        quest_cond(&world, PLAYER, Q565),
        Some(6),
        "no need to go round"
    );
    daily(&mut world, citizen, CITIZEN, Q585, 22904, 100);
    talk(&mut world, citizen, Q565);
    assert_eq!(quest_cond(&world, PLAYER, Q565), Some(6), "both of them");
    calm_the_flood(&mut world, citizen);
    set_level(&mut world, PLAYER, 88);
    assert!(page(&mut world, &mut rx, citizen, Q565).contains("32921-03.html"));
    assert_eq!(quest_cond(&world, PLAYER, Q565), Some(7));
    event(&mut world, citizen, Q565, "32921-04.html");
    event(&mut world, citizen, Q565, "32921-04.html");
    assert_eq!(item_count(&world, PLAYER, ADEN_SCROLL), 1);
    event(&mut world, citizen, Q565, "keepscroll");
    assert_eq!(quest_cond(&world, PLAYER, Q565), Some(8));
    event(&mut world, penny, Q565, "34413-07.html");
    assert!(quest_completed(&world, PLAYER, Q565));
    assert_eq!(guild_points(&world), 9841);
    assert_eq!(item_count(&world, PLAYER, 39498), 1);
}

/// 566 straight to Nerupa, for 586 and 774, at amity 4.
#[test]
fn q566_fairy_settlement_east() {
    let (mut world, _rx) = ti_world(90);
    let penny = npc_here(&mut world, PENNY);
    let nerupa = npc_here(&mut world, NERUPA);
    set_guild_points(&mut world, 19_901);
    talk(&mut world, penny, Q566);
    event(&mut world, penny, Q566, "34413-04.htm");
    event(&mut world, penny, Q566, "34413-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q566), Some(5));
    talk(&mut world, nerupa, Q566);
    daily(&mut world, nerupa, NERUPA, Q586, 19294, 25);
    daily(&mut world, nerupa, NERUPA, Q774, 22870, 300);
    event(&mut world, penny, Q566, "34413-07.html");
    assert!(quest_completed(&world, PLAYER, Q566));
    assert_eq!(guild_points(&world), 20_151);
}

/// 773 counts for a mate within 1000, 774 for the killer alone; and both
/// windows move with the kills.
#[test]
fn q773_and_q774_party_and_windows() {
    let (mut world, mut rx) = ti_world(90);
    let nerupa = npc_here(&mut world, NERUPA);
    mate_on(&mut world, Q773, 1, 900);
    kill(&mut world, 22863);
    let mate_kills = |world: &World| {
        let quests = world
            .objects
            .get_component::<model::components::social::Quests>(&MATE);
        quests.unwrap().0[Q773].get_int("killed_19705")
    };
    assert_eq!(mate_kills(&world), 1);
    talk(&mut world, nerupa, Q774);
    event(&mut world, nerupa, Q774, "30370-04.htm");
    assert!(log(&mut world, Q774).is_empty());
    drain(&mut rx);
    kill(&mut world, 23763);
    assert_eq!(log(&mut world, Q774), [(77405, true, 1)]);
    let window = server_packets::opcodes::EX_QUEST_NPC_LOG_LIST;
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, window)));
}

#[test]
fn q773_mate_out_of_range() {
    let (mut world, _rx) = ti_world(90);
    mate_on(&mut world, Q773, 1, 1300);
    kill(&mut world, 22863);
    let quests = world
        .objects
        .get_component::<model::components::social::Quests>(&MATE);
    assert_eq!(quests.unwrap().0[Q773].get_int("killed_19705"), 0);
}

/// 571–573: amity and level, five bosses by the player's own hand, and the
/// pay once, only for them (F213).
#[test]
fn q571_to_q573_field_raids() {
    for (quest, level, too_few, start, boss, log_id, pay) in [
        (
            "Q00571_SpecialMissionProofOfUnityFieldRaid",
            86,
            200,
            "select_mission",
            25944,
            57104,
            220,
        ),
        (
            "Q00572_SpecialMissionProofOfCourageFieldRaid",
            88,
            9600,
            "select_mission",
            26060,
            57204,
            240,
        ),
        (
            "Q00573_SpecialMissionProofOfStrengthFieldRaid",
            92,
            32_500,
            "34413-04.htm",
            26071,
            57304,
            260,
        ),
    ] {
        let (mut world, mut rx) = ti_world(level);
        let penny = npc_here(&mut world, PENNY);
        set_guild_points(&mut world, too_few);
        talk(&mut world, penny, quest);
        event(&mut world, penny, quest, start);
        assert_ne!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
        // However much amity there is (F213): the mission, not the refusal.
        set_guild_points(&mut world, 40_000);
        talk(&mut world, penny, quest);
        drain(&mut rx);
        event(&mut world, penny, quest, start);
        assert!(
            any_html(&mut rx).contains("set off on a mission"),
            "{quest}"
        );
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
        mate_on(&mut world, quest, 1, 100);
        for _ in 0..4 {
            kill(&mut world, boss);
        }
        assert_eq!(log(&mut world, quest), [(log_id, true, 4)]);
        event(&mut world, penny, quest, "34413-07.html");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
        kill(&mut world, boss);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2), "{quest}");
        assert_eq!(
            quest_cond(&world, MATE, quest),
            Some(1),
            "{quest}: their own"
        );
        event(&mut world, penny, quest, "34413-07.html");
        assert!(quest_completed(&world, PLAYER, quest));
        assert_eq!(guild_points(&world), 40_000 + pay);
    }
}

/// 574 and 576: one boss for the party. 574 is a daily, offered anew on the
/// next day's first click (F213); 576 is done once.
#[test]
fn q574_and_q576_one_boss() {
    for (quest, boss, scroll, pay, daily) in [
        (
            "Q00574_SpecialMissionNornilsGarden",
            25901,
            39503,
            130,
            true,
        ),
        (
            "Q00576_SpecialMissionDefeatSpezion",
            25779,
            39500,
            125,
            false,
        ),
    ] {
        let (mut world, mut rx) = ti_world(93);
        let penny = npc_here(&mut world, PENNY);
        set_guild_points(&mut world, 33_000);
        talk(&mut world, penny, quest);
        event(&mut world, penny, quest, "34413-04.htm");
        mate_on(&mut world, quest, 1, 100);
        kill(&mut world, boss);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2), "{quest}");
        assert_eq!(quest_cond(&world, MATE, quest), Some(2), "{quest}");
        event(&mut world, penny, quest, "34413-07.html");
        assert!(quest_completed(&world, PLAYER, quest));
        assert_eq!(item_count(&world, PLAYER, scroll), 1);
        assert_eq!(guild_points(&world), 33_000 + pay);
        set_level(&mut world, PLAYER, 93);
        new_day(&mut world, quest);
        let offered = page(&mut world, &mut rx, penny, quest).contains("34413-02.htm");
        assert_eq!(offered, daily, "{quest}");
    }
}

/// A mate out of the party's range gets nothing from the boss.
#[test]
fn q574_mate_out_of_range() {
    let quest = "Q00574_SpecialMissionNornilsGarden";
    let (mut world, _rx) = ti_world(93);
    mate_on(&mut world, quest, 1, 5000);
    kill(&mut world, 25901);
    assert_eq!(quest_cond(&world, MATE, quest), Some(1));
}

/// A cocoon comes with six violent guards, and a Cocoon Destroyer once in
/// three. Its buttons break it: a Contaminated Cocoon, or three fairies on
/// the player, enraged ones for the powerful attack.
#[test]
fn cocoons() {
    let (mut world, mut rx) = ti_world(90);
    let violent = [22867, 22875, 22883, 22891, 22899, 22907];
    let count =
        |world: &mut World, ids: &[i32]| ids.iter().map(|&id| npc_count(world, id)).sum::<usize>();
    let cocoon = npc_here(&mut world, 32920);
    let guards = count(&mut world, &violent);
    assert_eq!(guards, 6);

    // The contaminated cocoon: one roll of 0.
    first_talk(&mut world, cocoon);
    assert!(any_html(&mut rx).contains("LargeCocoon attackPowerful"));
    world.force_rolls([0]);
    event(&mut world, cocoon, "LargeCocoon", "attack");
    assert_eq!(npc_count(&mut world, 19394), 1);
    assert_eq!(npc_count(&mut world, 32920), 0);
    assert_eq!(count(&mut world, &violent), guards);

    let cocoon = npc_here(&mut world, 32919);
    let guards = count(&mut world, &violent);
    first_talk(&mut world, cocoon);
    world.force_rolls([1, 5]);
    event(&mut world, cocoon, "LargeCocoon", "attackPowerful");
    assert_eq!(npc_count(&mut world, 22886), 2, "two enraged knights");
    assert_eq!(npc_count(&mut world, 22910), 1, "and a witch");
    assert_eq!(count(&mut world, &violent), guards);
    let knight = npcs_of(&mut world, 22886)[0];
    let hate = world
        .objects
        .get_component::<model::npc::AggroList>(&knight);
    assert!(
        hate.is_some_and(|h| h.0.contains_key(&PLAYER)),
        "on the player"
    );
}
