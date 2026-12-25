//! Earth Wyrm Trasken's cave, Daichir at its door, and quest 759.

use super::level_80_tests::new_day;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, SPOT, npc_here};
use super::tauti_tests::{RAID, appear, give_quest, raid, strike};
use super::*;
use crate::game_loop::combat::target::is_targetable;
use crate::game_loop::helpers::in_zone;
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{TRASKEN, TRASKEN_LAIR as LAIR};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::quests::handle_creature_see_sweep;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::scripts::ai::bosses::trasken::{admin_abort, admin_respawn};

const SCRIPT: &str = "Trasken";
const DAICHIR: i32 = 30537;
const DEVICE: i32 = 33513;
const TIE: i32 = 29205;
const BIG_TIE: i32 = 29199;
const TEREDOR: i32 = 19160;
const TAIL: i32 = 29200;
const HEART: i32 = 19081;
const LARVA: i32 = 29208;
const CLOUD: i32 = 18998;
const HEART_HALL: i32 = 12109;
const CENTER: (i32, i32, i32) = (81208, -182095, -9895);
const Q759: &str = "Q00759_TheDwarvenNightmareContinues";

fn cave() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        TRASKEN,
        model::grand_boss::GrandBoss {
            boss_id: TRASKEN,
            loc_x: CENTER.0,
            loc_y: CENTER.1,
            loc_z: CENTER.2,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    world.cfg.grand_boss.trasken_min_players = 14;
    let daichir = npc_here(&mut world, DAICHIR);
    (world, rx, daichir)
}

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !game_loop::helpers::is_dead(world, o));
    all
}

fn within(world: &World, zone: i32) -> usize {
    let zone = world.data.zone_data.by_id(zone).unwrap();
    RAID.iter().filter(|&&m| in_zone(world, m, zone)).count()
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, TRASKEN).unwrap()
}

fn gather(world: &mut World, (x, y, z): (i32, i32, i32)) {
    for member in RAID {
        game_loop::death::teleport_player(world, member, x, y, z);
    }
    appear(world);
}

/// In through Daichir, and down to the wyrm himself.
fn to_trasken(world: &mut World, daichir: i32) -> i32 {
    event(world, daichir, "Daichir", "enterEarthWyrnCave");
    appear(world);
    assert_eq!(within(world, LAIR), RAID.len());
    assert_eq!(status(world), 2);
    assert_eq!(living(world, TIE).len(), 22, "once, not for everyone");
    let ties = [living(world, TIE), living(world, BIG_TIE)].concat();
    assert_eq!(ties.len(), 41);
    for &tie in &ties[..26] {
        npc_do_die(world, tie, PLAYER);
    }
    assert!(living(world, TEREDOR).is_empty());
    npc_do_die(world, ties[26], PLAYER);
    let teredors = living(world, TEREDOR);
    assert_eq!(teredors.len(), 29);
    for &teredor in &teredors[..18] {
        assert!(living(world, TAIL).is_empty());
        npc_do_die(world, teredor, PLAYER);
    }
    let tail = living(world, TAIL)[0];
    npc_do_die(world, tail, PLAYER);
    assert_eq!(living(world, LARVA).len(), 29);
    pass(world, 11);
    living(world, TRASKEN)[0]
}

/// Struck below 40%, he faints as soon as he is done with what he was casting.
fn faint(world: &mut World, trasken: i32, by: &[i32], at: (i32, i32, i32)) {
    for _ in 0..60 {
        for &member in by {
            set_position(world, member, at);
        }
        strike(world, trasken, 0.39);
        pass(world, 1);
        if within(world, HEART_HALL) > 0 {
            return;
        }
    }
    panic!("he never fainted");
}

#[test]
fn daichir_lets_a_raid_in() {
    let (mut world, mut rx, daichir) = cave();
    let refusal = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        event(world, daichir, "Daichir", "enterEarthWyrnCave");
        any_html(rx)
    };
    world.cfg.grand_boss.trasken_min_players = 15;
    let few = refusal(&mut world, &mut rx);
    assert!(few.contains(">15<") && few.contains(">112<"), "{few}");
    world.cfg.grand_boss.trasken_min_players = 14;
    set_level(&mut world, RAID[9], 84);
    assert!(refusal(&mut world, &mut rx).contains("85 Lvl"));
    set_level(&mut world, RAID[9], 99);
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    assert!(refusal(&mut world, &mut rx).contains("Association Leader"));
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
    grand_boss::set_status(&mut world, TRASKEN, 3);
    assert!(refusal(&mut world, &mut rx).contains("too late"));
    grand_boss::set_status(&mut world, TRASKEN, 0);

    event(&mut world, daichir, "Daichir", "enterEarthWyrnCave");
    appear(&mut world);
    assert_eq!(within(&world, LAIR), RAID.len());
    // The way out, for one.
    let device = game_loop::npc::spawn::spawn_npc_at(&mut world, DEVICE, 75445, -182112, -9880, 0);
    event(&mut world, device.unwrap(), SCRIPT, "exitEarthWyrnCave");
    appear(&mut world);
    assert_eq!(within(&world, LAIR), RAID.len() - 1);
    set_position(&mut world, PLAYER, SPOT);
    assert!(refusal(&mut world, &mut rx).contains("active siege"));

    // Tentacles drag or root whoever comes near.
    let tie = living(&world, TIE)[0];
    let at = pos_of(&world, tie).unwrap();
    game_loop::death::teleport_player(&mut world, RAID[1], at.0 + 100, at.1, at.2);
    appear(&mut world);
    handle_creature_see_sweep(&mut world);
    let casting = world
        .objects
        .has_component::<model::components::combat::Casting>(&tie);
    assert!(casting);

    // Everyone leaves: a quarter of an hour later he can be challenged again,
    // and the cave's own people are still there.
    gather(&mut world, SPOT);
    pass(&mut world, 890);
    assert_eq!(status(&world), 2);
    pass(&mut world, 21);
    assert_eq!(status(&world), 0);
    assert!(living(&world, TIE).is_empty() && living(&world, HEART).is_empty());
    assert_eq!(living(&world, DEVICE).len(), 1);
    // The second fight goes as the first did.
    to_trasken(&mut world, daichir);
    assert!(admin_abort(&mut world).contains("aborted"));
    appear(&mut world);
    assert_eq!((status(&world), within(&world, LAIR)), (0, 0));
    assert!(living(&world, TRASKEN).is_empty());
    assert!(admin_abort(&mut world).contains("can't"));
}

#[test]
fn the_heart_of_trasken_and_q759() {
    let (mut world, mut rx, daichir) = cave();
    assert!(page(&mut world, &mut rx, daichir, Q759).contains("98 or above"));
    set_level(&mut world, PLAYER, 99);
    talk(&mut world, daichir, Q759);
    event(
        &mut world,
        daichir,
        Q759,
        "daichir_priest_of_earth_q0759_08.htm",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q759), Some(1));
    give_quest(&mut world, RAID[13], Q759, "1");

    let trasken = to_trasken(&mut world, daichir);
    let far = (CENTER.0 + 1500, CENTER.1, CENTER.2);
    let beside = (CENTER.0 + 500, CENTER.1, CENTER.2);
    gather(&mut world, far);
    faint(&mut world, trasken, &[PLAYER], beside);
    // Only who stands by him, and only half of a raid of fourteen.
    assert_eq!(within(&world, HEART_HALL), 1);
    gather(&mut world, beside);
    let hall = (88110, -173795, -15980);
    set_position(&mut world, PLAYER, hall);
    pass(&mut world, 2);
    appear(&mut world);
    assert_eq!(within(&world, HEART_HALL), 7);
    assert_eq!(within(&world, LAIR), 7);
    pass(&mut world, 5);
    assert_eq!(within(&world, HEART_HALL), 7);

    let heart = living(&world, HEART)[0];
    npc_do_die(&mut world, heart, PLAYER);
    assert!(!game_loop::helpers::is_dead(&world, trasken));
    pass(&mut world, 6);
    appear(&mut world);
    assert!(living(&world, TRASKEN).is_empty());
    assert_eq!(status(&world), 3);
    assert_eq!(within(&world, LAIR), RAID.len());
    assert!(living(&world, LARVA).is_empty());
    // Nothing of the fight goes on.
    pass(&mut world, 600);
    assert!(living(&world, TEREDOR).is_empty());
    assert_eq!((status(&world), within(&world, LAIR)), (3, RAID.len()));
    for member in [PLAYER, RAID[13]] {
        assert_eq!(quest_cond(&world, member, Q759), Some(2));
    }

    set_position(&mut world, PLAYER, SPOT);
    assert!(page(&mut world, &mut rx, daichir, Q759).contains("Did it go well"));
    drain(&mut rx);
    event(
        &mut world,
        daichir,
        Q759,
        "daichir_priest_of_earth_q0759_16.htm",
    );
    assert!(any_html(&mut rx).contains("Splendid"), "F231");
    assert!(page(&mut world, &mut rx, daichir, Q759).contains("daily quest"));
    new_day(&mut world, Q759);
    assert!(page(&mut world, &mut rx, daichir, Q759).contains("Are you ready"));

    assert!(admin_respawn(&mut world).contains("has been respawned"));
    assert_eq!(status(&world), 0);
    assert!(living(&world, TRASKEN).is_empty(), "he waits for a raid");
}

#[test]
fn trasken_hides_strikes_and_dies_of_blows_too() {
    let (mut world, _rx, daichir) = cave();
    let trasken = to_trasken(&mut world, daichir);
    let beside = (CENTER.0 + 500, CENTER.1, CENTER.2);
    gather(&mut world, beside);
    // Each blow may leave a puddle — whose poison an invulnerable player
    // would block (`isDebuffBlocked`): this one only cannot die.
    world.objects.add_components(
        &PLAYER,
        AdminFlags {
            undying: true,
            ..Default::default()
        },
    );
    let mut poisoned = false;
    for _ in 0..40 {
        strike(&mut world, trasken, 0.9);
        pass(&mut world, 11);
        poisoned |= has_buff(&world, PLAYER, 14334);
    }
    assert!(poisoned);
    assert!(pos_of(&world, trasken).unwrap() == CENTER);

    // He goes under, and comes up elsewhere or here, as hurt as he was.
    game_loop::quests::timers::add(&mut world, SCRIPT, "spawn_rnd", 100, trasken, 0, false);
    pass(&mut world, 2);
    assert!(!is_targetable(&world, trasken));
    pass(&mut world, 10);
    assert!(is_targetable(&world, trasken));
    let vitals = world
        .objects
        .get_component::<model::components::stats::Vitals>(&trasken);
    assert!(vitals.unwrap().cur_hp < f64::from(vitals.unwrap().max_hp) * 0.95);

    npc_do_die(&mut world, trasken, PLAYER);
    assert_eq!(status(&world), 3, "F231");
    assert!(world.trasken.is_none());
    pass(&mut world, 60);
    assert!(living(&world, CLOUD).is_empty() && living(&world, HEART).is_empty());
}

/// Nine minutes by the heart, then everyone is out.
#[test]
fn a_raid_too_slow_by_the_heart() {
    let (mut world, _rx, daichir) = cave();
    let trasken = to_trasken(&mut world, daichir);
    gather(&mut world, (CENTER.0 + 500, CENTER.1, CENTER.2));
    faint(
        &mut world,
        trasken,
        &RAID,
        (CENTER.0 + 500, CENTER.1, CENTER.2),
    );
    appear(&mut world);
    assert_eq!(within(&world, HEART_HALL), 7);
    pass(&mut world, 500);
    assert_eq!(status(&world), 2);
    pass(&mut world, 50);
    appear(&mut world);
    assert_eq!(status(&world), 0);
    assert_eq!((within(&world, HEART_HALL), within(&world, LAIR)), (0, 0));
    assert!(living(&world, TRASKEN).is_empty());
}
