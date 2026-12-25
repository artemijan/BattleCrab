//! The story of the Ancient City of Arcan: quests 466, 10301–10307 and
//! 10310–10312.

use super::hunters_guild_tests::{MATE, mate_on};
use super::isle_of_souls_tests::kill_rolling;
use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use crate::game_loop::quests;

const LADA: i32 = 33100;
const SLASKI: i32 = 32893;
const IZAEL: i32 = 32894;
const NOETI: i32 = 32895;
const NAOMI: i32 = 32896;
const Q466: &str = "Q00466_PlacingMySmallPower";
const Q10301: &str = "Q10301_ShadowOfTerrorBlackishRedFog";
const Q10302: &str = "Q10302_UnsettlingShadowAndRumors";
const Q10303: &str = "Q10303_CrossroadsBetweenLightAndDarkness";
const Q10304: &str = "Q10304_ForForgottenHeroes";
const Q10305: &str = "Q10305_UnstoppableFutileEfforts";
const Q10306: &str = "Q10306_TheCorruptedLeader";
const Q10307: &str = "Q10307_TheCorruptedLeaderHisTruth";
const Q10310: &str = "Q10310_TwistedCreationTree";
const Q10311: &str = "Q10311_PeacefulDaysAreOver";
const Q10312: &str = "Q10312_AbandonedGodsCreature";

/// Lada's letter comes with the mark once, its page starts the quest, and the
/// crystals come once. The wisp is paid for with a stone off the page only.
#[test]
fn q10301_shadow_of_terror() {
    let (mut world, mut rx) = ti_world(88);
    let [lada, wilds, slaski] = [LADA, 33489, SLASKI].map(|n| npc_here(&mut world, n));
    for _ in 0..2 {
        quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10301);
    }
    assert_eq!(item_count(&world, PLAYER, 17725), 1);
    quests::dispatch::notify_item_talk(&mut world, 1, PLAYER, 17725);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10301),
            item_count(&world, PLAYER, 17725)
        ),
        (Some(1), 0)
    );
    quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10301);
    assert_eq!(item_count(&world, PLAYER, 17725), 0, "no letter once begun");

    for _ in 0..2 {
        event(&mut world, lada, Q10301, "33100-04.htm");
        event(&mut world, lada, Q10301, "giveCrystals");
    }
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10301),
            item_count(&world, PLAYER, 17604)
        ),
        (Some(2), 10)
    );

    quests::notify_skill_see(&mut world, PLAYER, wilds, 33489, 12001, 1, &[], false);
    let wisps = npcs_of(&mut world, 27456);
    assert_eq!(wisps.len(), 3);
    event(&mut world, slaski, Q10301, "giveReward_9546");
    assert_eq!(item_count(&world, PLAYER, 9546), 0, "no wisp yet");
    for (roll, caught) in [(300, 0), (299, 1)] {
        world.force_rolls([roll]);
        quests::notify_attack(&mut world, PLAYER, wisps[0], 27456, None, false, 1.0);
        world.clear_forced_rolls();
        assert_eq!(item_count(&world, PLAYER, 17588), caught);
    }
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10301),
            item_count(&world, PLAYER, 17604)
        ),
        (Some(3), 0)
    );

    assert!(page(&mut world, &mut rx, slaski, Q10301).contains("32893-02.html"));
    event(&mut world, slaski, Q10301, "giveReward_57");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10301),
        Some(3),
        "only the page's stones"
    );
    event(&mut world, slaski, Q10301, "giveReward_9550");
    assert!(quest_completed(&world, PLAYER, Q10301));
    assert_eq!(
        (
            item_count(&world, PLAYER, 9550),
            item_count(&world, PLAYER, 17380)
        ),
        (15, 1)
    );
}

/// 10302 goes round Arcan step by step and ends with the Old Roll of Paper,
/// which a double click turns into 10304 at 90, though it is a quest item
/// with no page (F216).
#[test]
fn q10302_and_the_old_roll_of_paper() {
    let (mut world, mut rx) = ti_world(88);
    let [merchant, izael, cas, kay, kitt] =
        [32898, IZAEL, 32901, 32903, 32902].map(|n| npc_here(&mut world, n));
    talk(&mut world, merchant, Q10302);
    event(&mut world, merchant, Q10302, "32898-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10302), None, "10301 first");
    complete(&mut world, Q10301);
    talk(&mut world, merchant, Q10302);
    event(&mut world, merchant, Q10302, "32898-03.htm");
    for (step, npc, button) in [
        (2, izael, "32894-02.html"),
        (3, cas, "32901-02.html"),
        (4, kay, "32903-02.html"),
        (5, kitt, "32902-02.html"),
        (6, izael, "32894-06.html"),
    ] {
        event(&mut world, merchant, Q10302, "giveReward_9546");
        talk(&mut world, npc, Q10302);
        event(&mut world, npc, Q10302, button);
        assert_eq!(quest_cond(&world, PLAYER, Q10302), Some(step));
    }
    event(&mut world, merchant, Q10302, "giveReward_9551");
    assert_eq!(
        (
            item_count(&world, PLAYER, 9546),
            item_count(&world, PLAYER, 9551)
        ),
        (0, 15)
    );

    let roll = {
        let bag = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
        bag.items()
            .iter()
            .find(|i| i.item_id == 34033)
            .unwrap()
            .object_id
    };
    set_level(&mut world, PLAYER, 89);
    use_item(&mut world, roll);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10304),
            item_count(&world, PLAYER, 34033)
        ),
        (Some(0), 1)
    );
    set_level(&mut world, PLAYER, 90);
    use_item(&mut world, roll);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10304),
            item_count(&world, PLAYER, 34033)
        ),
        (Some(1), 0)
    );
    assert!(page(&mut world, &mut rx, izael, Q10304).contains("32894-02.htm"));
}

/// 10303: one kill in a hundred leaves a Trace, a double click starts it, the
/// refused one keeps silent for a minute, and only one of the two pays.
#[test]
fn q10303_crossroads() {
    let (mut world, mut rx) = ti_world(90);
    let [jonah, priest] = [32909, 33361].map(|n| npc_here(&mut world, n));
    kill_rolling(&mut world, 22863, 1);
    assert_eq!(item_count(&world, PLAYER, 17747), 0);
    kill_rolling(&mut world, 22863, 0);
    assert_eq!(item_count(&world, PLAYER, 17747), 1);
    give_item(&mut world, PLAYER, 990_010, 17747, 1);
    use_item(&mut world, 990_010);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10303),
            item_count(&world, PLAYER, 17820)
        ),
        (Some(1), 1)
    );

    assert!(page(&mut world, &mut rx, jonah, Q10303).contains("32909-02.htm"));
    event(&mut world, jonah, Q10303, "32909-04.html");
    assert!(!page(&mut world, &mut rx, jonah, Q10303).contains("32909-02.htm"));
    assert!(page(&mut world, &mut rx, priest, Q10303).contains("33361-02.htm"));
    advance_world(&mut world, 610);
    assert!(page(&mut world, &mut rx, jonah, Q10303).contains("32909-02.htm"));

    event(&mut world, priest, Q10303, "33361-03.html");
    event(&mut world, jonah, Q10303, "32909-03.html");
    let circlets: i64 = (16098..=16101)
        .map(|id| item_count(&world, PLAYER, id))
        .sum();
    let hats: i64 = [13505, 16108, 16102, 16105]
        .map(|id| item_count(&world, PLAYER, id))
        .iter()
        .sum();
    assert_eq!(
        (circlets, hats, item_count(&world, PLAYER, 17820)),
        (1, 0, 0)
    );
}

/// 10304: a party of seven to go, the bosses in their order for everyone near,
/// and Ron's death ends it, which in Java it did not (F216).
#[test]
fn q10304_for_forgotten_heroes() {
    let (mut world, mut rx) = ti_world(90);
    let izael = npc_here(&mut world, IZAEL);
    complete(&mut world, Q10302);
    quests::dispatch::notify_tutorial_mark(&mut world, 1, PLAYER, 10304);
    assert_eq!(item_count(&world, PLAYER, 34033), 1);
    quests::dispatch::notify_item_talk(&mut world, 1, PLAYER, 34033);
    event(&mut world, izael, Q10304, "reward1");
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10304),
            item_count(&world, PLAYER, 36563)
        ),
        (Some(1), 0)
    );

    drain(&mut rx);
    event(&mut world, izael, Q10304, "condition");
    assert!(any_html(&mut rx).contains("7 members"));
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    let (x, y, z) = (p.x, p.y, p.z);
    let mut members = vec![PLAYER];
    for i in 0..6 {
        let _rx = ingame_player(&mut world, 20 + i, 7410 + i as i32, x, y, z);
        members.push(7410 + i as i32);
    }
    make_party(&mut world, &members, LootRule::FindersKeepers);
    drain(&mut rx);
    event(&mut world, izael, Q10304, "condition");
    assert!(any_html(&mut rx).contains("32894-06.htm"));

    event(&mut world, izael, Q10304, "32894-06.htm");
    kill(&mut world, 25825);
    for (boss, step) in [
        (25837, 3),
        (25840, 4),
        (25845, 5),
        (25841, 6),
        (25838, 6),
        (25838, 6),
        (25839, 7),
        (25846, 8),
        (25839, 8),
        (25825, 9),
    ] {
        kill(&mut world, boss);
        assert_eq!(quest_cond(&world, PLAYER, Q10304), Some(step), "{boss}");
    }
    event(&mut world, izael, Q10304, "reward2");
    assert!(quest_completed(&world, PLAYER, Q10304));
    assert_eq!(
        (
            item_count(&world, PLAYER, 17526),
            item_count(&world, PLAYER, 17527)
        ),
        (1, 1)
    );
}

/// 10305 counts the cocoons broken, however it is done, but not a client's
/// word for it; then Kimerian twice. 10307's page sends on to its next step
/// (F216).
#[test]
fn q10305_to_q10307() {
    let (mut world, mut rx) = ti_world(90);
    let [noeti, naomi] = [NOETI, NAOMI].map(|n| npc_here(&mut world, n));
    complete(&mut world, Q10302);
    talk(&mut world, noeti, Q10305);
    event(&mut world, noeti, Q10305, "32895-05.html");
    for _ in 0..9 {
        event(&mut world, noeti, Q10305, "NOTIFY_Q10305");
    }
    for (n, how) in ["attack", "attackPowerful", "attack", "attack", "attack"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(quest_cond(&world, PLAYER, Q10305), Some(1), "{n}");
        let cocoon = npc_here(&mut world, if n == 0 { 32919 } else { 32920 });
        event(&mut world, cocoon, "LargeCocoon", how);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10305), Some(2));
    event(&mut world, noeti, Q10305, "giveReward_9547");
    assert_eq!(item_count(&world, PLAYER, 9547), 15);

    set_level(&mut world, PLAYER, 90);
    talk(&mut world, naomi, Q10306);
    event(&mut world, naomi, Q10306, "32896-03.htm");
    kill(&mut world, 25745);
    drain(&mut rx);
    event(&mut world, naomi, Q10306, "32896-06.html");
    assert!(any_html(&mut rx).contains("token to express"));
    let crystals: i64 = (9552..=9557).map(|id| item_count(&world, PLAYER, id)).sum();
    assert_eq!((crystals, item_count(&world, PLAYER, 17527)), (1, 2));

    set_level(&mut world, PLAYER, 90);
    talk(&mut world, naomi, Q10307);
    event(&mut world, naomi, Q10307, "32896-04.htm");
    event(&mut world, noeti, Q10307, "32895-04.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10307),
        Some(1),
        "not paid at once"
    );
    kill(&mut world, 25745);
    assert!(page(&mut world, &mut rx, naomi, Q10307).contains("32896-07.html"));
    drain(&mut rx);
    event(&mut world, naomi, Q10307, "32896-07.html");
    assert!(any_html(&mut rx).contains("32896-08.html"));
    event(&mut world, naomi, Q10307, "32896-08.html");
    assert!(page(&mut world, &mut rx, noeti, Q10307).contains("32895-02.html"));
    event(&mut world, noeti, Q10307, "32895-04.html");
    assert!(quest_completed(&world, PLAYER, Q10307));
    assert_eq!(item_count(&world, PLAYER, 17527), 7);
}

/// 10310 wants ten of every kind, the Outdoor Gardener with them (F216); the
/// party kills Apherus for 10312, and 10311 follows that.
#[test]
fn q10310_to_q10312() {
    let (mut world, _rx) = ti_world(90);
    let [selina, horpina, slaski] = [33032, 33031, SLASKI].map(|n| npc_here(&mut world, n));
    complete(&mut world, Q10302);
    talk(&mut world, selina, Q10310);
    event(&mut world, selina, Q10310, "33032-04.htm");
    event(&mut world, horpina, Q10310, "33031-03.html");
    for creature in [22947, 22948, 22949, 22951, 22950] {
        assert_eq!(quest_cond(&world, PLAYER, Q10310), Some(2));
        for _ in 0..10 {
            kill(&mut world, creature);
        }
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10310), Some(3));
    event(&mut world, horpina, Q10310, "giveReward_9548");
    assert_eq!(item_count(&world, PLAYER, 9548), 11);

    set_level(&mut world, PLAYER, 90);
    talk(&mut world, selina, Q10311);
    event(&mut world, selina, Q10311, "33032-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10311), None, "10312 first");
    talk(&mut world, horpina, Q10312);
    event(&mut world, horpina, Q10312, "33031-04.htm");
    event(&mut world, horpina, Q10312, "gift2");
    assert_eq!(item_count(&world, PLAYER, 17527), 0, "Apherus lives");
    mate_on(&mut world, Q10312, 1, 100);
    kill(&mut world, 25775);
    assert_eq!(quest_cond(&world, MATE, Q10312), Some(2));
    event(&mut world, horpina, Q10312, "gift1");
    assert_eq!(
        (19305..=19308)
            .map(|id| item_count(&world, PLAYER, id))
            .sum::<i64>(),
        4
    );

    set_level(&mut world, PLAYER, 90);
    talk(&mut world, selina, Q10311);
    event(&mut world, selina, Q10311, "33032-04.htm");
    event(&mut world, slaski, Q10311, "32893-05.html");
    assert!(quest_completed(&world, PLAYER, Q10311));
}

/// 466: five of each, then five tonics, then the certificate, once a day.
#[test]
fn q466_placing_my_small_power() {
    let (mut world, mut rx) = ti_world(90);
    let [asterios, noeti] = [30154, NOETI].map(|n| npc_here(&mut world, n));
    talk(&mut world, asterios, Q466);
    event(&mut world, asterios, Q466, "30154-03.htm");
    event(&mut world, asterios, Q466, "30154-05.html");
    assert_eq!(item_count(&world, PLAYER, 30384), 0, "not yet");
    event(&mut world, noeti, Q466, "32895-03.html");
    for (monster, item, chance) in [(19394, 17598, 7), (22867, 17597, 10), (22870, 17599, 12)] {
        kill_rolling(&mut world, monster, 99);
        assert_eq!(item_count(&world, PLAYER, item), 0, "{chance}");
        for _ in 0..6 {
            kill_rolling(&mut world, monster, 0);
        }
        assert_eq!(item_count(&world, PLAYER, item), 5);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q466), Some(3));
    talk(&mut world, noeti, Q466);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q466),
            item_count(&world, PLAYER, 17603)
        ),
        (Some(4), 1)
    );
    talk(&mut world, noeti, Q466);
    assert_eq!(quest_cond(&world, PLAYER, Q466), Some(4), "no tonics");
    give_item(&mut world, PLAYER, 990_011, 17596, 5);
    talk(&mut world, noeti, Q466);
    assert_eq!(quest_cond(&world, PLAYER, Q466), Some(5));
    event(&mut world, asterios, Q466, "30154-05.html");
    assert_eq!(
        (
            item_count(&world, PLAYER, 30384),
            item_count(&world, PLAYER, 17596)
        ),
        (1, 0)
    );
    assert!(page(&mut world, &mut rx, asterios, Q466).contains("once a day"));
    new_day(&mut world, Q466);
    assert!(page(&mut world, &mut rx, asterios, Q466).contains("30154-02.htm"));
}
