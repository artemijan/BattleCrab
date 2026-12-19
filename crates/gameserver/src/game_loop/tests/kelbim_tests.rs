//! Kelbim in the Atelia Castle, the Teleport Devices, and quest 10841.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, npc_here, talk};
use super::tauti_tests::{RAID, appear, casts, give_quest, pass, raid, strike};
use super::*;
use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{in_zone, is_dead};
use crate::game_loop::npc::minions::is_raid_minion;
use crate::game_loop::npc::npc_do_die;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::scripts::kelbim::{CASTLE, KELBIM};

const DEVICE: i32 = 34052;
const EXIT: i32 = 34053;
const GUARD: i32 = 26129;
const GUARDIANS: [i32; 2] = [26126, 26127];
const SHOUT: i32 = 19597;
const DOOR: i32 = 18_190_002;
const Q10841: &str = "Q10841_DeepInsideAteliaFortress";

fn fortress() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    world.grand_bosses.insert(
        KELBIM,
        model::grand_boss::GrandBoss {
            boss_id: KELBIM,
            loc_x: 0,
            loc_y: 0,
            loc_z: 0,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    world.cfg.grand_boss.kelbim_min_players = 14;
    let door = test_door(DOOR, crate::data::door_data::DoorOpenMethod::None);
    model::door::spawn_door_for_test(&mut world, door);
    let device = npc_here(&mut world, DEVICE);
    (world, rx, device)
}

fn living(world: &World, npc: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc).to_vec();
    all.retain(|&o| !is_dead(world, o));
    all
}

fn status(world: &World) -> i32 {
    grand_boss::status(world, KELBIM).unwrap()
}

fn within(world: &World) -> usize {
    let zone = world.data.zone_data.by_id(CASTLE).unwrap();
    RAID.iter().filter(|&&m| in_zone(world, m, zone)).count()
}

/// In by the device, and five minutes later before Kelbim.
fn to_kelbim(world: &mut World, device: i32) -> i32 {
    talk(world, device, "Kelbim");
    appear(world);
    assert_eq!((within(world), status(world)), (RAID.len(), 1));
    pass(world, 301);
    assert_eq!(status(world), 2);
    assert!(living(world, KELBIM).is_empty());
    pass(world, 25);
    living(world, KELBIM)[0]
}

#[test]
fn the_device_lets_a_raid_in() {
    let (mut world, mut rx, device) = fortress();
    grand_boss::resolve_at_boot(&mut world);
    assert!(world.geo.doors.is_open(DOOR), "F242");
    first_talk(&mut world, device);
    assert!(any_html(&mut rx).contains("Script Kelbim"));
    let refusal = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>| {
        drain(rx);
        talk(world, device, "Kelbim");
        any_html(rx)
    };
    world.cfg.grand_boss.kelbim_min_players = 15;
    assert!(refusal(&mut world, &mut rx).contains("at least 15 members"));
    world.cfg.grand_boss.kelbim_min_players = 14;
    let home = pos_of(&world, RAID[5]).unwrap();
    set_position(&mut world, RAID[5], (home.0 + 1500, home.1, home.2));
    assert!(
        refusal(&mut world, &mut rx).contains("at least 14 members"),
        "F242"
    );
    set_position(&mut world, RAID[5], home);
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    assert!(refusal(&mut world, &mut rx).contains("Association Leader"));
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
    grand_boss::set_status(&mut world, KELBIM, 2);
    assert!(refusal(&mut world, &mut rx).contains("Cannot enter"));
    grand_boss::set_status(&mut world, KELBIM, 0);

    let kelbim = to_kelbim(&mut world, device);
    strike(&mut world, kelbim, 0.5);
    let still = crate::model::components::combat::CoreAiDisabled;
    world.objects.add_components(&kelbim, still);
    pass(&mut world, 880);
    assert_eq!(status(&world), 2);
    pass(&mut world, 31);
    appear(&mut world);
    assert_eq!((within(&world), status(&world)), (0, 0));
    assert!(world.kelbim.is_none() && living(&world, GUARD).is_empty());
}

#[test]
fn kelbim_calls_his_guards_and_falls() {
    let (mut world, mut rx, device) = fortress();
    grand_boss::resolve_at_boot(&mut world);
    give_quest(&mut world, PLAYER, Q10841, "1");
    let kelbim = to_kelbim(&mut world, device);
    strike(&mut world, kelbim, 0.85);
    assert!(living(&world, GUARD).is_empty());
    let mut guards = 0;
    for (stage, health) in [(2, 0.79), (3, 0.59), (4, 0.39), (5, 0.19), (6, 0.04)] {
        for npc in [GUARD, GUARDIANS[0], GUARDIANS[1]] {
            for oid in living(&world, npc) {
                assert!(is_raid_minion(&world, oid));
                npc_do_die(&mut world, oid, 0);
            }
        }
        strike(&mut world, kelbim, health);
        guards = living(&world, GUARD).len();
        let guardians: usize = GUARDIANS.iter().map(|&g| living(&world, g).len()).sum();
        assert!((stage * 5 / 2..=stage * 5).contains(&guards), "{guards}");
        assert!((stage..=stage * 2).contains(&guardians), "{guardians}");
        strike(&mut world, kelbim, health);
        assert_eq!(living(&world, GUARD).len(), guards, "once for each mark");
    }
    let at = pos_of(&world, kelbim).unwrap();
    set_position(&mut world, PLAYER, at);
    npc_do_die(&mut world, kelbim, PLAYER);
    assert_eq!((status(&world), living(&world, GUARD).len()), (3, guards));
    assert_eq!(quest_cond(&world, PLAYER, Q10841), Some(2));
    assert!(!world.geo.doors.is_open(DOOR));
    assert!(world.grand_bosses[&KELBIM].respawn_time > commons::util::now_millis());
    // Out by the other device.
    let exit = living(&world, EXIT)[0];
    let at = pos_of(&world, exit).unwrap();
    set_position(&mut world, PLAYER, at);
    first_talk(&mut world, exit);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -55_730);
    pass(&mut world, 1801);
    appear(&mut world);
    assert_eq!((within(&world), living(&world, GUARD).len()), (0, 0));
    assert!(living(&world, EXIT).is_empty());
    assert_eq!(status(&world), 3);

    drain(&mut rx);
    grand_boss::handle_grand_boss_respawn(&mut world, KELBIM);
    assert_eq!(status(&world), 0);
    assert!(world.geo.doors.is_open(DOOR));
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| p[0] == 0xD3), "the earth quakes");
}

#[test]
fn he_shakes_the_place() {
    let (mut world, _rx, device) = fortress();
    let kelbim = to_kelbim(&mut world, device);
    strike(&mut world, kelbim, 0.9);
    let mut shouts = Vec::new();
    for _ in 0..200 {
        pass(&mut world, 1);
        shouts = living(&world, SHOUT);
        if !shouts.is_empty() {
            break;
        }
    }
    assert!((1..=RAID.len()).contains(&shouts.len()));
    let cast = world
        .objects
        .get_component::<model::components::combat::Casting>(&shouts[0])
        .map(|c| c.0.skill_id);
    let spells = [23693, 23694, 23695, 23700];
    assert!(cast.is_some_and(|s| spells.contains(&s)), "F242: {cast:?}");
    assert!(casts(&mut world, shouts[0], None, 5).is_empty());
    pass(&mut world, 56);
    assert!(!living(&world, SHOUT).contains(&shouts[0]));
}
