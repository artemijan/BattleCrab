//! Herphah's six lessons for the Adventure Guild's amity (10560–10565).

use super::penny_missions_tests::PENNY;
use super::*;
use crate::game_loop::quests;
use crate::game_loop::testutils::story::{
    PLAYER, complete, created, guild_points, npc_here, talk_page, ti_world,
};

const HERPHAH: i32 = 34362;
const Q10560: &str = "Q10560_WayOfWanderingKnight";
const Q10561: &str = "Q10561_AcrossTheDeathLine";
const Q10562: &str = "Q10562_TakeUpArms";
const SOULSHOT: i32 = 22433;

fn set_guild_points(world: &mut World, points: i32) {
    game_loop::helpers::set_player_var_int(world, PLAYER, "ADVENTURE_GUILD", points);
}

/// Each button at its step, each step with a `talk_page`, and the guide's buffs.
#[test]
fn q10560_way_of_the_wandering_knight() {
    let (mut world, mut rx) = ti_world(98);
    let [herphah, penny, guide] = [HERPHAH, PENNY, 32327].map(|n| npc_here(&mut world, n));
    assert!(talk_page(&mut world, &mut rx, herphah, Q10560).contains("Only characters above"));
    set_level(&mut world, PLAYER, 85);
    talk(&mut world, herphah, Q10560);
    event(&mut world, herphah, Q10560, "34362-04.htm");
    event(&mut world, herphah, Q10560, "34362-14.html");
    event(&mut world, herphah, Q10560, "34362-12.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10560), Some(1), "F223");
    assert!(talk_page(&mut world, &mut rx, herphah, Q10560).contains("34362-05.html"));
    event(&mut world, herphah, Q10560, "34362-07.html");

    drain(&mut rx);
    event(&mut world, guide, Q10560, "32327-03.html");
    assert!(any_html(&mut rx).contains("Warrior's Harmony</font>"));
    event(&mut world, guide, Q10560, "Warrior");
    assert_eq!(quest_cond(&world, PLAYER, Q10560), Some(3));
    for skill in [15642, 15649, 15653] {
        assert!(affected(&world, PLAYER, skill), "{skill}");
    }
    event(&mut world, herphah, Q10560, "34362-10.html");
    assert!(talk_page(&mut world, &mut rx, herphah, Q10560).contains("34362-11.html"));
    event(&mut world, herphah, Q10560, "34362-12.html");
    event(&mut world, penny, Q10560, "34413-02.html");
    set_guild_points(&mut world, 200);
    event(&mut world, penny, Q10560, "34413-04.html");
    event(&mut world, herphah, Q10560, "34362-14.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10560), Some(6), "no amity yet");
    set_guild_points(&mut world, 201);
    event(&mut world, penny, Q10560, "34413-04.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10560), Some(7));
    event(&mut world, herphah, Q10560, "34362-14.html");
    assert!(quest_completed(&world, PLAYER, Q10560));
    assert_eq!(item_count(&world, PLAYER, SOULSHOT), 1500);
    assert_eq!(item_count(&world, PLAYER, 48072), 1);
}

/// Penny's 200 points come once, not at every word and not for starting anew.
#[test]
fn q10561_across_the_death_line() {
    let (mut world, mut rx) = ti_world(85);
    let [herphah, penny] = [HERPHAH, PENNY].map(|n| npc_here(&mut world, n));
    assert!(talk_page(&mut world, &mut rx, herphah, Q10561).contains("Way Of Wandering Knight"));
    complete(&mut world, Q10560);
    set_guild_points(&mut world, 3000);
    for _ in 0..2 {
        talk(&mut world, herphah, Q10561);
        event(&mut world, herphah, Q10561, "34362-04.htm");
        event(&mut world, herphah, Q10561, "34362-07.html");
        event(&mut world, penny, Q10561, "34413-02.html");
        for _ in 0..3 {
            assert!(
                talk_page(&mut world, &mut rx, penny, Q10561).contains("To reach Amity Level 2")
            );
        }
        assert_eq!(guild_points(&world), 3200, "F223");
        event(&mut world, penny, Q10561, "34413-04.html");
        assert_eq!(quest_cond(&world, PLAYER, Q10561), Some(3));
        let abort = 10561i32.to_le_bytes();
        quests::handle_request_quest_abort(&mut world, 1, &abort);
    }
    talk(&mut world, herphah, Q10561);
    event(&mut world, herphah, Q10561, "34362-04.htm");
    event(&mut world, herphah, Q10561, "34362-07.html");
    event(&mut world, penny, Q10561, "34413-02.html");
    set_guild_points(&mut world, 4001);
    event(&mut world, penny, Q10561, "34413-04.html");
    event(&mut world, herphah, Q10561, "34362-09.html");
    assert!(quest_completed(&world, PLAYER, Q10561));
    assert_eq!(item_count(&world, PLAYER, 34985), 1);
}

#[test]
fn q10562_take_up_arms() {
    let (mut world, _rx) = ti_world(85);
    let [herphah, penny] = [HERPHAH, PENNY].map(|n| npc_here(&mut world, n));
    talk(&mut world, herphah, Q10562);
    event(&mut world, herphah, Q10562, "34362-04.htm");
    assert_ne!(
        quest_cond(&world, PLAYER, Q10562),
        Some(1),
        "F223: after 10561"
    );
    complete(&mut world, Q10561);
    talk(&mut world, herphah, Q10562);
    event(&mut world, herphah, Q10562, "34362-04.htm");
    event(&mut world, penny, Q10562, "34413-02.html");
    set_guild_points(&mut world, 9600);
    talk(&mut world, penny, Q10562);
    event(&mut world, herphah, Q10562, "34362-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10562), Some(2));
    set_guild_points(&mut world, 9601);
    talk(&mut world, penny, Q10562);
    event(&mut world, herphah, Q10562, "34362-06.html");
    assert!(quest_completed(&world, PLAYER, Q10562));
    assert_eq!(item_count(&world, PLAYER, 38767), 1);
}

/// 10563–10565, by the menu's rows: the fourth, fifth and sixth level. Who
/// lacks the lesson before is told so, not that it is over (F223).
#[test]
fn herphahs_last_lessons() {
    const LAST: &str = "Q10565_NothingIsImpossible";
    let lessons = [
        (10563, "Q10563_ControlOfPower", 19901, 38895),
        (10564, "Q10564_ProveProgress", 32501, 47005),
        (10565, LAST, 47201, 48470),
    ];
    let (mut world, mut rx) = ti_world(85);
    let [herphah, penny] = [HERPHAH, PENNY].map(|n| npc_here(&mut world, n));
    for (before, (_, quest, ..)) in ["Take Up Arms", "Control of Power", "Prove Progress"]
        .into_iter()
        .zip(lessons)
    {
        let page = talk_page(&mut world, &mut rx, herphah, quest);
        assert!(page.contains(before), "{quest}: {page}");
        created(&mut world, quest);
        event(&mut world, herphah, quest, "quest_accept");
        assert_ne!(quest_cond(&world, PLAYER, quest), Some(1), "{quest}");
    }
    complete(&mut world, Q10562);
    for (id, quest, enough, reward) in lessons {
        set_level(&mut world, PLAYER, 85);
        talk(&mut world, herphah, quest);
        menu(&mut world, PLAYER, herphah, id, 9);
        assert!(!quest_completed(&world, PLAYER, quest), "F223");
        drain(&mut rx);
        menu(&mut world, PLAYER, herphah, id, 1);
        assert!(any_html(&mut rx).contains("reply=2"));
        event(&mut world, herphah, quest, "quest_accept");
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
        menu(&mut world, PLAYER, penny, id, 2);
        menu(&mut world, PLAYER, penny, id, 1);
        set_guild_points(&mut world, enough - 1);
        menu(&mut world, PLAYER, penny, id, 2);
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(2),
            "not amity enough"
        );
        set_guild_points(&mut world, enough);
        assert!(talk_page(&mut world, &mut rx, penny, quest).contains("reply=2"));
        menu(&mut world, PLAYER, penny, id, 2);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3));
        menu(&mut world, PLAYER, herphah, id, 9);
        assert!(quest_completed(&world, PLAYER, quest));
        assert_eq!(item_count(&world, PLAYER, reward), 1);
    }
    assert!(talk_page(&mut world, &mut rx, herphah, LAST).contains("already completed"));
}
