//! The Garden of Genesis' and the Fairy Settlement's other dailies, and the
//! way to the Orbis Temple: quests 462, 465, 468, 469, 749 and 10315–10318.

use super::hunters_guild_tests::{MATE, mate_on};
use super::isle_of_souls_tests::kill_rolling;
use super::level_74_to_79_tests::kill_until;
use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, complete, kill, npc_here, ti_world};
use super::*;
use crate::game_loop::quests;

const LYDIA: i32 = 32892;
const OPERA: i32 = 32946;
const CITIZEN: i32 = 32921;
const RAFINI: i32 = 34356;
const Q462: &str = "Q00462_StuffedAncientHeroes";
const Q465: &str = "Q00465_WeAreFriends";
const Q468: &str = "Q00468_BeLostInTheMysteriousScent";
const Q469: &str = "Q00469_SuspiciousGardener";
const Q749: &str = "Q00749_TiesWithTheGuardians";
const Q773: &str = "Q00773_ToCalmTheFlood";
const Q774: &str = "Q00774_DreamingOfPeace";
const Q10307: &str = "Q10307_TheCorruptedLeaderHisTruth";
const Q10315: &str = "Q10315_ToThePrisonOfDarkness";
const Q10316: &str = "Q10316_UndecayingMemoryOfThePast";
const Q10317: &str = "Q10317_OrbisWitch";
const Q10318: &str = "Q10318_DecayingDarkness";

/// 468 and 469: so many of each, two certificates only then, once a day.
#[test]
fn q468_and_q469_garden_dailies() {
    let (mut world, mut rx) = ti_world(90);
    let [selina, horpina] = [33032, 33031].map(|n| npc_here(&mut world, n));
    for (npc, id, quest, monsters, needed, done) in [
        (
            selina,
            33032,
            Q468,
            &[22958, 22959, 22962, 22960][..],
            10,
            "come by tomorrow",
        ),
        (horpina, 33031, Q469, &[22964][..], 30, "once a day"),
    ] {
        let before = item_count(&world, PLAYER, 30385);
        talk(&mut world, npc, quest);
        event(&mut world, npc, quest, &format!("{id}-03.htm"));
        event(&mut world, npc, quest, &format!("{id}-06.html"));
        assert_eq!(item_count(&world, PLAYER, 30385), before, "not yet");
        for &monster in monsters {
            assert_eq!(quest_cond(&world, PLAYER, quest), Some(1));
            for _ in 0..needed {
                kill(&mut world, monster);
            }
        }
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(2));
        event(&mut world, npc, quest, &format!("{id}-06.html"));
        assert_eq!(item_count(&world, PLAYER, 30385), before + 2);
        assert!(page(&mut world, &mut rx, npc, quest).contains(done));
        new_day(&mut world, quest);
        assert!(page(&mut world, &mut rx, npc, quest).contains(&format!("{id}-02.htm")));
    }
}

/// 465: only a freed citizen who bears the player's name, once each, and the
/// flute for two marks.
#[test]
fn q465_we_are_friends() {
    let (mut world, mut rx) = ti_world(88);
    let refugee = npc_here(&mut world, CITIZEN);
    talk(&mut world, refugee, Q465);
    event(&mut world, refugee, Q465, "32921-03.htm");
    event(&mut world, refugee, Q465, "32921-08.html");
    assert_eq!(item_count(&world, PLAYER, 17378), 0, "not yet");
    let name = game_loop::helpers::player_name(&world, PLAYER).unwrap();
    let stranger = npc_here(&mut world, 32923);
    event(&mut world, stranger, Q465, "32923-02.html");
    assert_eq!(item_count(&world, PLAYER, 17377), 0, "another's");
    for marks in 1..=2 {
        let freed = npc_here(&mut world, 32923);
        game_loop::npc::set_npc_title(&mut world, freed, name.clone());
        assert!(page(&mut world, &mut rx, freed, Q465).contains("32923-02.html"));
        event(&mut world, freed, Q465, "32923-02.html");
        event(&mut world, freed, Q465, "32923-02.html");
        assert_eq!(item_count(&world, PLAYER, 17377), marks);
    }
    event(&mut world, refugee, Q465, "32921-08.html");
    assert_eq!(
        (
            item_count(&world, PLAYER, 17378),
            item_count(&world, PLAYER, 17377)
        ),
        (1, 0)
    );
    assert!((1..=4).contains(&item_count(&world, PLAYER, 30384)));
}

fn rafini(world: &mut World, npc: i32, reply: i32) {
    quests::dispatch::notify_menu_select(
        world,
        1,
        PLAYER,
        npc,
        &format!("menu_select?ask=749&reply={reply}"),
    );
}

fn amity(world: &World) -> i32 {
    game_loop::helpers::player_var_int(world, PLAYER, "MOTHER_TREE_GUARDIANS", 0)
}

/// 749: the basic mission for one daily; from amity 1 the intermediate one
/// for both, with the token's double pay, to the Mother Tree Guardians (F217).
#[test]
fn q749_ties_with_the_guardians() {
    let (mut world, mut rx) = ti_world(90);
    let [npc, refugee, nerupa] = [RAFINI, CITIZEN, 30370].map(|n| npc_here(&mut world, n));
    let hand_in = |world: &mut World, npc: i32, quest: &str, button: &str| {
        talk(world, npc, quest);
        let quests = world
            .objects
            .get_component_mut::<model::components::social::Quests>(&PLAYER)
            .unwrap();
        let qs = quests.0.get_mut(quest).unwrap();
        qs.state = model::quest::state::STARTED;
        qs.vars.insert("cond".into(), "2".into());
        event(world, npc, quest, button);
        assert!(quest_completed(world, PLAYER, quest));
        set_level(world, PLAYER, 90);
    };
    let flood = "fairy_civilian_quest_q0773_10.htm";

    assert!(page(&mut world, &mut rx, npc, Q749).contains("reply=1"));
    event(&mut world, npc, Q749, "quest_accept");
    rafini(&mut world, npc, 22);
    assert_eq!(quest_cond(&world, PLAYER, Q749), Some(1), "not trusted yet");
    rafini(&mut world, npc, 21);
    rafini(&mut world, npc, 3101);
    assert_eq!(
        (quest_cond(&world, PLAYER, Q749), amity(&world)),
        (Some(2), 0)
    );
    hand_in(&mut world, refugee, Q773, flood);
    assert_eq!(quest_cond(&world, PLAYER, Q749), Some(4));
    rafini(&mut world, npc, 3102);
    assert_eq!(quest_cond(&world, PLAYER, Q749), Some(4), "no token");
    rafini(&mut world, npc, 3101);
    assert_eq!(amity(&world), 100);

    for quest in [Q749, Q773] {
        new_day(&mut world, quest);
    }
    set_level(&mut world, PLAYER, 90);
    game_loop::helpers::set_player_var_int(&mut world, PLAYER, "MOTHER_TREE_GUARDIANS", 500);
    give_item(&mut world, PLAYER, 990_020, 48030, 1);
    talk(&mut world, npc, Q749);
    event(&mut world, npc, Q749, "quest_accept");
    rafini(&mut world, npc, 22);
    hand_in(&mut world, refugee, Q773, flood);
    assert_eq!(quest_cond(&world, PLAYER, Q749), Some(3));
    hand_in(&mut world, nerupa, Q774, "30370-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q749), Some(5));
    rafini(&mut world, npc, 3202);
    assert_eq!((amity(&world), item_count(&world, PLAYER, 48030)), (900, 0));
}

/// 10315 after 10307 (or 10311), Spezion by the party for 10316, and Lydia.
#[test]
fn q10315_to_q10317() {
    let (mut world, mut rx) = ti_world(95);
    let [slaski, opera, lydia] = [32893, OPERA, LYDIA].map(|n| npc_here(&mut world, n));
    assert!(page(&mut world, &mut rx, slaski, Q10315).contains("level 90"));
    complete(&mut world, Q10307);
    talk(&mut world, slaski, Q10315);
    event(&mut world, slaski, Q10315, "32893-04.htm");
    event(&mut world, opera, Q10315, "32946-03.html");
    assert_eq!(item_count(&world, PLAYER, 17526), 1);

    set_level(&mut world, PLAYER, 95);
    talk(&mut world, opera, Q10316);
    event(&mut world, opera, Q10316, "32946-05.htm");
    event(&mut world, opera, Q10316, "pouch");
    assert_eq!(item_count(&world, PLAYER, 34861), 0, "Spezion wakes");
    mate_on(&mut world, Q10316, 1, 100);
    kill(&mut world, 25779);
    assert_eq!(quest_cond(&world, MATE, Q10316), Some(2));
    event(&mut world, opera, Q10316, "pouch");
    assert_eq!(item_count(&world, PLAYER, 34861), 2);

    set_level(&mut world, PLAYER, 95);
    talk(&mut world, opera, Q10317);
    event(&mut world, opera, Q10317, "32946-06.htm");
    event(&mut world, lydia, Q10317, "32892-02.html");
    assert!(quest_completed(&world, PLAYER, Q10317));
}

/// 10318: a struck monster turns into its cursed self five times in a hundred,
/// and those leave the residues, to the mate too (F217).
#[test]
fn q10318_decaying_darkness() {
    let (mut world, _rx) = ti_world(95);
    let lydia = npc_here(&mut world, LYDIA);
    complete(&mut world, Q10317);
    talk(&mut world, lydia, Q10318);
    event(&mut world, lydia, Q10318, "32892-05.htm");
    for (orbis, cursed) in [(22911, 18978), (22915, 18979), (22927, 18983)] {
        let monster = npc_here(&mut world, orbis);
        for (roll, turned) in [(5, 0), (4, 1)] {
            world.force_rolls([roll]);
            quests::notify_attack(&mut world, PLAYER, monster, orbis, None, false, 1.0);
            world.clear_forced_rolls();
            assert_eq!(npc_count(&mut world, cursed), turned, "{cursed}");
        }
        assert_eq!(npc_count(&mut world, orbis), 0);
    }
    kill_until(&mut world, Q10318, 18980, 1);
    assert_eq!(
        (
            quest_cond(&world, PLAYER, Q10318),
            item_count(&world, PLAYER, 17733)
        ),
        (Some(2), 8)
    );
    mate_on(&mut world, Q10318, 1, 100);
    for _ in 0..40 {
        kill_rolling(&mut world, 18980, 0);
    }
    assert_eq!(quest_cond(&world, MATE, Q10318), Some(2), "the mate's own");
    event(&mut world, lydia, Q10318, "32892-07.html");
    assert!(quest_completed(&world, PLAYER, Q10318));
}

/// 462: two certificates for one champion, then one for each.
#[test]
fn q462_stuffed_ancient_heroes() {
    let (mut world, _rx) = ti_world(95);
    let lydia = npc_here(&mut world, LYDIA);
    complete(&mut world, Q10317);
    let mut paid = 0;
    for (champions, pay) in [(1, 2), (2, 2), (4, 4)] {
        talk(&mut world, lydia, Q462);
        event(&mut world, lydia, Q462, "32892-05.htm");
        event(&mut world, lydia, Q462, "32892-08.html");
        assert_eq!(item_count(&world, PLAYER, 30386), paid, "none killed");
        for champion in 25760..25760 + champions {
            kill(&mut world, champion);
        }
        event(&mut world, lydia, Q462, "32892-08.html");
        paid += pay;
        assert_eq!(item_count(&world, PLAYER, 30386), paid);
        new_day(&mut world, Q462);
    }
}
