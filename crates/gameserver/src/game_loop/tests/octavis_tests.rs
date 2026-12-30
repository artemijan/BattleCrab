//! Orbis Temple's arena (instances 180 and 181), Lydia, and her quests (10351,
//! 10354, 10704).

use super::ai_others_tests::first_talk;
use super::instance_script_tests::door_open;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, complete, npc_here};
use super::tauti_tests::{RAID, alive, appear, casts, give_quest, raid, strike};
use super::*;
use crate::game_loop::combat::target::is_targetable;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};

const SCRIPT: &str = "OctavisWarzone";
const LYDIA: i32 = 32892;
const Q10318: &str = "Q10318_DecayingDarkness";
const Q10351: &str = "Q10351_OwnerOfHall";
const Q10354: &str = "Q10354_ResurrectedOwnerOfHall";
const Q10704: &str = "Q10704_BottleOfOctavisSoul";
const DOOR_1: i32 = 26210002;
const DOOR_2: i32 = 26210001;
const BATTLE: (i32, i32, i32) = (208720, 120576, -10000);

/// The NPC ids of one arena.
struct Arena {
    octavis: [i32; 3],
    beast: i32,
    minion: i32,
    gladiator: i32,
}
const COMMON: Arena = Arena {
    octavis: [29191, 29193, 29194],
    beast: 29192,
    minion: 22929,
    gladiator: 22928,
};
const EXTREME: Arena = Arena {
    octavis: [29209, 29211, 29212],
    beast: 29210,
    minion: 23087,
    gladiator: 23086,
};

fn place_all(world: &mut World, at: (i32, i32, i32)) {
    for member in RAID {
        set_position(world, member, at);
        // `setXYZ` moves the region too: the bosses' `checkHate` forgets an
        // attacker outside their surrounding regions.
        visibility::update_region(world, member);
    }
}

/// From the doors to the last Octavis; returns him.
fn storm(world: &mut World, id: i32, arena: &Arena) -> i32 {
    // The doors open before whoever comes near, and close a minute later.
    assert!(!door_open(world, id, DOOR_1));
    place_all(world, (209450, 120576, -10000));
    game_loop::quests::handle_creature_see_sweep(world);
    pass(world, 2);
    assert!(door_open(world, id, DOOR_1) && !door_open(world, id, DOOR_2));
    pass(world, 4);
    assert!(door_open(world, id, DOOR_2));
    // F228: one stands between the doors when they close.
    place_all(world, BATTLE);
    set_position(world, RAID[1], (209100, 120576, -10000));
    pass(world, 60);
    appear(world);
    assert!(!door_open(world, id, DOOR_1) && !door_open(world, id, DOOR_2));
    let left = pos_of(world, RAID[1]).unwrap();
    assert_eq!((left.0, left.1), (BATTLE.0, BATTLE.1));
    // Who comes after that is taken there.
    set_position(world, RAID[2], (210000, 120576, -10000));
    game_loop::space::zones::revalidate_zone(world, RAID[2], true);
    let late = pos_of(world, RAID[2]).unwrap();
    assert_eq!((late.0, late.1), (BATTLE.0, BATTLE.1));
    appear(world);

    pass(world, 28);
    let [beast, octavis] = [arena.beast, arena.octavis[0]]
        .map(|n| alive(world, id, n))
        .map(|found| {
            assert_eq!(found.len(), 1);
            found[0]
        });
    assert!(!is_targetable(world, octavis));
    // Round and round they go.
    let mut west = false;
    let mut east = false;
    for _ in 0..60 {
        game_loop::npc::walkers::walker_tick(world);
        pass(world, 1);
        let b = pos_of(world, beast).unwrap();
        west |= b.0 < 206700;
        east |= b.0 > 207700;
        let o = pos_of(world, octavis).unwrap();
        assert!((o.0 - b.0).abs() < 1600 && (o.1 - b.1).abs() < 1600);
    }
    assert!(west && east);
    // It falls below half, and he can be struck.
    strike(world, beast, 0.4);
    pass(world, 6);
    assert!(is_targetable(world, octavis));
    let cast = casts(world, beast, Some(100), 60);
    assert!(
        cast.len() >= 3 && cast.iter().all(|s| [14023, 14024].contains(s)),
        "{cast:?}"
    );
    strike(world, octavis, 0.75);
    let cast = casts(world, octavis, Some(60), 60);
    if arena.octavis[0] == EXTREME.octavis[0] {
        assert!(
            cast.len() >= 3 && cast.iter().all(|&s| s == 14025),
            "{cast:?}"
        );
    } else {
        assert!(cast.is_empty(), "{cast:?}");
    }
    npc_do_die(world, octavis, PLAYER);
    assert!(alive(world, id, arena.beast).is_empty());

    // F228: whoever struck the last blow leaves, and it goes on.
    place_all(world, BATTLE);
    game_loop::space::instances::exit(world, PLAYER);
    appear(world);
    pass(world, 14);
    let second = alive(world, id, arena.octavis[1]);
    assert_eq!(second.len(), 1);
    let second = second[0];
    let lydia = npc_here(world, LYDIA);
    event(world, lydia, SCRIPT, "reenterInstance");
    appear(world);
    assert_eq!(instance_of(world, PLAYER), id);
    place_all(world, BATTLE);

    assert!(alive(world, id, arena.gladiator).is_empty());
    strike(world, second, 0.995);
    pass(world, 8);
    assert_eq!(alive(world, id, arena.gladiator).len(), 1);
    assert!(door_open(world, id, 26210101));
    pass(world, 25);
    assert_eq!(alive(world, id, arena.gladiator).len(), 6);
    assert!(!door_open(world, id, 26210101), "closed behind him");
    for _ in 0..5 {
        pass(world, 30);
        strike(world, second, 0.9);
    }
    assert!(!alive(world, id, arena.minion).is_empty());
    let cast = casts(world, second, Some(200), 240);
    assert!(cast.contains(&14026) && cast.contains(&14027), "{cast:?}");
    // One falls just before Octavis does, and does not come back.
    let fallen = alive(world, id, arena.gladiator)[0];
    npc_do_die(world, fallen, PLAYER);
    npc_do_die(world, second, PLAYER);
    assert!(alive(world, id, arena.gladiator).is_empty());
    assert!(alive(world, id, arena.minion).is_empty());
    pass(world, 20);
    let last = alive(world, id, arena.octavis[2]);
    assert_eq!(last.len(), 1);
    let last = last[0];
    place_all(world, BATTLE);
    // Struck now and then, or he gives up the fight after two minutes.
    let mut cast = Vec::new();
    for _ in 0..10 {
        strike(world, last, 0.9);
        cast.extend(casts(world, last, None, 60));
    }
    assert!(cast.iter().any(|s| [14030, 14031].contains(s)), "{cast:?}");
    assert!(alive(world, id, arena.gladiator).is_empty(), "F228");
    let p = pos_of(world, last).unwrap();
    place_all(world, p);
    last
}

/// 2026-12-25 02:00 UTC: a whole in-game day (4 real hours) boundary plus two
/// real hours, so the in-game clock shows 12:00 (day).
const IN_GAME_NOON: i64 = 1_798_156_800_000 + 7_200_000;

#[test]
fn the_common_arena_and_q10351() {
    let (mut world, mut rx, _) = raid();
    // Octavis's skill picks are rolls; unseeded, a run under load once drew
    // no 14030/14031 in the last phase's ten minutes.
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    // Pin the clock to in-game noon. The in-game day is four real hours and
    // its first hour is night, which changes combat (`is_night_at` in the
    // attack formula) and so how many rolls the fight draws before Octavis
    // picks a skill: against the real clock this test failed one hour in four.
    world.forced_now_millis = Some(IN_GAME_NOON);
    let lydia = npc_here(&mut world, LYDIA);
    assert!(page(&mut world, &mut rx, lydia, Q10351).contains("Decaying Darkness"));
    complete(&mut world, Q10318);
    talk(&mut world, lydia, Q10351);
    event(&mut world, lydia, Q10351, "32892-08.html");
    event(&mut world, lydia, Q10351, "32892-05.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10351), Some(1));
    give_quest(&mut world, RAID[13], Q10351, "1");

    drain(&mut rx);
    first_talk(&mut world, lydia);
    assert!(any_html(&mut rx).contains("fight Octavis"));
    event(&mut world, lydia, SCRIPT, "reenterInstance");
    assert_eq!(instance_of(&world, PLAYER), 0);
    set_level(&mut world, RAID[13], 94);
    drain(&mut rx);
    event(&mut world, lydia, SCRIPT, "enterEasyInstance");
    assert!(any_html(&mut rx).contains("under level 95"));
    set_level(&mut world, RAID[13], 95);
    event(&mut world, lydia, SCRIPT, "enterEasyInstance");
    assert!(any_html(&mut rx).contains("defeat Octavis"));
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    appear(&mut world);
    for member in RAID {
        assert_eq!(instance_of(&world, member), id);
    }
    let octavis = storm(&mut world, id, &COMMON);
    npc_do_die(&mut world, octavis, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10351), Some(2));
    assert_eq!(quest_cond(&world, RAID[13], Q10351), Some(2), "F228");
    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 180, now).0.is_some());
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());

    let lydia = npc_here(&mut world, LYDIA);
    drain(&mut rx);
    event(&mut world, lydia, Q10351, "32892-08.html");
    assert!(!any_html(&mut rx).contains("%name%"));
    assert!(quest_completed(&world, PLAYER, Q10351));
    assert_eq!(item_count(&world, PLAYER, 19461), 1);
}

#[test]
fn the_extreme_arena_and_q10354_twice() {
    let (mut world, mut rx, _) = raid();
    // Octavis's skill picks are rolls; unseeded, a run under load once drew
    // no 14030/14031 in the last phase's ten minutes.
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    // Day, whatever the real hour: see `the_common_arena_and_q10351`.
    world.forced_now_millis = Some(IN_GAME_NOON);
    let lydia = npc_here(&mut world, LYDIA);
    complete(&mut world, Q10351);
    talk(&mut world, lydia, Q10354);
    event(&mut world, lydia, Q10354, "32892-04.htm");
    set_level(&mut world, RAID[13], 96);
    drain(&mut rx);
    event(&mut world, lydia, SCRIPT, "enterExtremeInstance");
    assert!(any_html(&mut rx).contains("under level 97"));
    set_level(&mut world, RAID[13], 97);
    event(&mut world, lydia, SCRIPT, "enterExtremeInstance");
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    appear(&mut world);
    let octavis = storm(&mut world, id, &EXTREME);
    npc_do_die(&mut world, octavis, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10354), Some(2));
    game_loop::space::instances::exit(&mut world, PLAYER);
    appear(&mut world);

    let lydia = npc_here(&mut world, LYDIA);
    let adena = item_count(&world, PLAYER, 57);
    event(&mut world, lydia, Q10354, "32892-07.html");
    assert!(quest_completed(&world, PLAYER, Q10354));
    assert_eq!(item_count(&world, PLAYER, 34884), 1);
    assert_eq!(item_count(&world, PLAYER, 57), adena + 23_655_000);

    // The bottle for a second run, which pays a bottle alone.
    set_level(&mut world, PLAYER, 97);
    talk(&mut world, lydia, Q10704);
    drain(&mut rx);
    event(&mut world, lydia, Q10704, "32892-05.html");
    assert!(any_html(&mut rx).contains("32892-06.html"), "F228");
    event(&mut world, lydia, Q10704, "32892-06.html");
    assert!(quest_completed(&world, PLAYER, Q10704));
    assert_eq!(item_count(&world, PLAYER, 34884), 0);
    talk(&mut world, lydia, Q10354);
    event(&mut world, lydia, Q10354, "32892-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10354), Some(1));
    let quests = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    let qs = quests.0.get_mut(Q10354).unwrap();
    qs.vars.insert("cond".into(), "2".into());
    event(&mut world, lydia, Q10354, "32892-07.html");
    assert_eq!(item_count(&world, PLAYER, 34884), 1);
    assert_eq!(item_count(&world, PLAYER, 57), adena + 23_655_000);
}
