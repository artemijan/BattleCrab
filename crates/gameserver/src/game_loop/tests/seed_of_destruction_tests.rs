//! The Seed of Destruction: its fortress, its state and its energy seeds, and
//! quests 777 and 779.

use super::ai_others_tests::first_talk;
use super::talking_island_tests::{PLAYER, npc_here};
use super::tauti_tests::{RAID, appear, give_quest, raid, strike};
use super::*;
use crate::game_loop::helpers::{instance_of, is_dead};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::skills::trap;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::upkeep::global_vars;
use crate::scripts::ai::others::energy_seeds;
use data::seed_of_destruction::SodPlace;

const ALLENOS: i32 = 32526;
const OBELISK: i32 = 18776;
const TIAT: i32 = 29163;
const GUARD: i32 = 29162;
const FORTRESS_DOOR: i32 = 12240030;
const Q777: &str = "Q00777_SlayDarkLordTiat";
const Q779: &str = "Q00779_UtilizeTheDarknessSeedOfDestruction";
const CHARM: i32 = 38575;
const TOTEM: i32 = 38579;

fn living(world: &World, npc: i32) -> Vec<i32> {
    let all = world.npcs_with_id(npc);
    all.iter()
        .copied()
        .filter(|&o| !is_dead(world, o))
        .collect()
}

/// The channel is in the fortress.
fn inside() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, _) = raid();
    let allenos = npc_here(&mut world, ALLENOS);
    talk(&mut world, allenos, "Stage1");
    appear(&mut world);
    let id = instance_of(&world, PLAYER);
    assert_ne!(id, 0);
    for member in RAID {
        assert_eq!(instance_of(&world, member), id);
    }
    (world, rx, id)
}

fn status(world: &World, id: i32) -> i32 {
    world.instances.get(id).unwrap().status
}

fn must_kill(world: &World, id: i32) -> Vec<i32> {
    let npcs = &world.instances.get(id).unwrap().npcs;
    let value = |oid: &i32| {
        world
            .objects
            .get_component::<model::npc::Npc>(oid)
            .is_some_and(|n| n.script_value == 1)
    };
    npcs.iter()
        .copied()
        .filter(|o| value(o) && !is_dead(world, *o))
        .collect()
}

fn slay(world: &mut World, npcs: &[i32]) {
    for &npc in npcs {
        npc_do_die(world, npc, PLAYER);
    }
}

fn door(world: &World, id: i32, door_id: i32) -> i32 {
    let doors = &world.instances.get(id).unwrap().doors;
    *doors
        .iter()
        .find(|d| {
            world
                .objects
                .get_component::<model::door::Door>(d)
                .is_some_and(|d| d.door_id == door_id)
        })
        .unwrap()
}

fn open(world: &World, id: i32, door_id: i32) -> bool {
    let door = door(world, id, door_id);
    world
        .objects
        .get_component::<model::components::space::InstanceDoorOpen>(&door)
        .unwrap()
        .0
}

/// The throne room's door is open and Tiat is yet to come.
fn at_the_throne() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx, id) = inside();
    for _ in 0..2 {
        let garrison = must_kill(&world, id);
        slay(&mut world, &garrison);
    }
    for npc in [OBELISK, 18777, 18778] {
        if npc == OBELISK {
            world.instances.get_mut(id).unwrap().status = 4;
        }
        let devices = living(&world, npc);
        slay(&mut world, &devices);
    }
    assert_eq!(status(&world, id), 7);
    (world, rx, id)
}

fn meet_tiat(world: &mut World) -> i32 {
    let zone = world.data.zone_data.by_id(60010).unwrap().territory.clone();
    let (min_x, max_x, min_y, max_y) = zone.bounds();
    let z = zone.mid_z();
    let (x, y) = ((min_x + max_x) / 2, (min_y + max_y) / 2);
    assert!(zone.contains_2d(x, y));
    game_loop::combat::death::teleport_player(world, PLAYER, x, y, z);
    appear(world);
    pass(world, 1);
    living(world, TIAT)[0]
}

#[test]
fn every_garrison_stands_somewhere_and_every_must_kill_is_heard() {
    let data = &dist::game_data_owned().seed_of_destruction;
    let script = world_scripts();
    let heard = script.kill_npcs().to_vec();
    assert_eq!(data.spawns.len(), 9);
    assert!(data.zones.len() >= 50);
    for spawn in data.spawns.values().flatten() {
        if let SodPlace::InZone { zone, count } = spawn.place {
            assert!(count > 0 && data.zones.contains_key(&zone), "{zone}");
        }
        assert!(!spawn.must_kill || heard.contains(&spawn.npc_id));
    }
}

fn world_scripts() -> std::sync::Arc<dyn crate::game_loop::quests::QuestScript> {
    let (world, _rx) = super::talking_island_tests::ti_world(95);
    world.quests.by_name("Stage1").unwrap()
}

#[test]
fn the_fortress_falls_room_by_room() {
    let (mut world, _rx, id) = inside();
    assert_eq!(status(&world, id), 1);
    assert!(!open(&world, id, 12240001) && living(&world, OBELISK).is_empty());
    // All but one will not do.
    let garrison = must_kill(&world, id);
    assert_eq!(garrison.len(), 21);
    slay(&mut world, &garrison[1..]);
    assert_eq!(status(&world, id), 1);
    slay(&mut world, &garrison[..1]);
    assert_eq!(status(&world, id), 2);
    assert!(open(&world, id, 12240001) && !open(&world, id, 12240003));
    let square = must_kill(&world, id);
    assert_eq!(square.len(), 48);
    slay(&mut world, &square);
    assert_eq!(status(&world, id), 3);

    let obelisk = living(&world, OBELISK)[0];
    strike(&mut world, obelisk, 0.9);
    assert_eq!(status(&world, id), 4);
    slay(&mut world, &[obelisk]);
    assert_eq!(status(&world, id), 5);
    assert!(open(&world, id, 12240003) && !open(&world, id, 12240027));
    let devices = living(&world, 18777);
    assert_eq!(devices.len(), 3);
    slay(&mut world, &devices[..2]);
    assert_eq!(status(&world, id), 5);
    slay(&mut world, &devices[2..]);
    assert_eq!(status(&world, id), 6);
    assert!(open(&world, id, 12240027) && !open(&world, id, 12240031));
    let devices = living(&world, 18778);
    assert_eq!(devices.len(), 2);
    slay(&mut world, &devices);
    assert_eq!(status(&world, id), 7);
    assert!(open(&world, id, 12240031) && living(&world, TIAT).is_empty());
}

#[test]
fn tiat_dies_and_the_seed_counts_it() {
    let (mut world, mut rx, id) = at_the_throne();
    for member in RAID {
        give_quest(&mut world, member, Q777, "1");
    }
    drain(&mut rx);
    let tiat = meet_tiat(&mut world);
    assert_eq!(status(&world, id), 8);
    let guards = living(&world, GUARD);
    assert_eq!(guards.len(), 5);
    slay(&mut world, &guards[..1]);
    assert_eq!(living(&world, GUARD).len(), 5, "another at once");

    let now = world.now_millis();
    assert!(world.instances.instance_time(PLAYER, 110, now).0.is_none());
    strike(&mut world, tiat, 0.49);
    assert_eq!(status(&world, id), 9);
    assert!(world.instances.instance_time(PLAYER, 110, now).0.is_some());
    assert_eq!(living(&world, 18696).len(), 4);
    pass(&mut world, 4);
    let hp = world.objects.get_component::<Vitals>(&tiat).unwrap();
    assert_eq!(hp.cur_hp, f64::from(hp.max_hp), "she heals");
    strike(&mut world, tiat, 0.49);
    assert_eq!(status(&world, id), 9, "but once");

    let at = pos_of(&world, tiat).unwrap();
    for member in RAID {
        set_position(&mut world, member, at);
    }
    npc_do_die(&mut world, tiat, PLAYER);
    for member in RAID {
        assert_eq!(quest_cond(&world, member, Q777), 2, "{member}");
    }
    assert_eq!(global_vars::get_i64(&world, "SoDTiatKilled", 0), 1);
    assert!(living(&world, GUARD).is_empty());
    pass(&mut world, 301);
    assert!(world.instances.get(id).is_none());
}

fn quest_cond(world: &World, player: i32, quest: &str) -> i32 {
    world
        .objects
        .get_component::<model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(quest))
        .map_or(0, |q| q.cond())
}

#[test]
fn a_destroyed_device_sends_no_one() {
    let (mut world, _rx, id) = at_the_throne();
    let tiat = meet_tiat(&mut world);
    strike(&mut world, tiat, 0.49);
    let sent = |world: &World| world.instances.get_var(id, "deviceCount");
    pass(&mut world, 10);
    assert_eq!(sent(&world), 4);
    let devices = living(&world, 18696);
    slay(&mut world, &devices[1..]);
    pass(&mut world, 10);
    assert_eq!(sent(&world), 5);
}

#[test]
fn the_fortress_door_is_broken_down() {
    let (mut world, _rx, id) = at_the_throne();
    let gate = door(&world, id, FORTRESS_DOOR);
    assert!(game_loop::siege::attackable_door(&world, PLAYER, gate));
    let closed = door(&world, id, 12240001);
    assert!(!game_loop::siege::attackable_door(&world, PLAYER, closed));
    pass(&mut world, 11);
    assert!(living(&world, 18696).is_empty());
    game_loop::siege::damage_door(&mut world, gate, 10);
    pass(&mut world, 11);
    assert_eq!(living(&world, 18696).len(), 2);
    assert!(!open(&world, id, FORTRESS_DOOR));
    // In here the way is shut, and then it is not; the world's own door is
    // left alone.
    let (south, north) = ((-251_436, 214_200, -12_080), (-251_436, 214_600, -12_080));
    let shut = |world: &World, instance| {
        let doors = &world.geo.doors;
        doors.check_doors_between(instance, south, north, false)
    };
    let template = world.data.door_data.get(FORTRESS_DOOR).unwrap().clone();
    // The grid learns of doors at boot, which a test world has not had, so
    // the instance's closed copy (registered at creation, before the grid knew
    // the door) is registered again here.
    crate::game_loop::npc::doors::spawn_door_for_test(&mut world, template);
    world.geo.doors.set_open_in(id, FORTRESS_DOOR, false);
    assert!(!shut(&world, 0), "it stands open in the world");
    assert!(shut(&world, id));
    game_loop::siege::damage_door(&mut world, gate, i32::MAX);
    assert!(open(&world, id, FORTRESS_DOOR));
    // `Door.isAutoAttackable` answers a script-attackable door at once, broken
    // or not; the attack and skill paths test its death themselves (round 51).
    assert!(game_loop::siege::attackable_door(&world, PLAYER, gate));
    assert!(game_loop::combat::target_is_dead(&world, gate));
    assert!(!shut(&world, id));
    world.geo.doors.set_open(FORTRESS_DOOR, false);
    assert!(shut(&world, 0) && !shut(&world, id));
    instances::destroy(&mut world, id);
    assert!(!shut(&world, id), "nothing is left of it");
}

#[test]
fn traps_call_the_garrison_on_players_alone() {
    let (mut world, _rx, id) = inside();
    let first = world.npcs_with_id(18771)[0];
    let count = |world: &World| [22541, 22544].map(|n| living(world, n).len());
    let before = count(&world);
    let (x, y, z) = pos_of(&world, first).unwrap();
    game_loop::npc::spawn::spawn_npc_at(&mut world, 22536, x, y, z, 0).unwrap();
    pass(&mut world, 5);
    assert!(trap::is_trap(&world, first));
    assert_eq!(count(&world), before);
    game_loop::combat::death::teleport_player(&mut world, PLAYER, x + 100, y, z);
    appear_one(&mut world);
    pass(&mut world, 3);
    assert_eq!(count(&world), [before[0] + 2, before[1] + 2]);
    assert_eq!(instance_of(&world, living(&world, 22541)[before[0]]), id);
    pass(&mut world, 5);
    assert_eq!(count(&world), [before[0] + 2, before[1] + 2], "once");
}

#[test]
fn the_tenth_tiat_opens_the_seed_for_half_a_day() {
    let (mut world, _rx) = super::talking_island_tests::ti_world(95);
    assert_eq!(world.cfg.gracia_seeds.tiat_kills, 10);
    energy_seeds::start(&mut world);
    let destruction = |world: &World| living(world, 32602).len();
    let annihilation = world.energy_seeds.len();
    assert!(annihilation > 0);
    for _ in 0..9 {
        energy_seeds::tiat_killed(&mut world);
    }
    assert_eq!(energy_seeds::sod_state(&world), 1);
    assert_eq!(destruction(&world), 0);
    energy_seeds::tiat_killed(&mut world);
    assert_eq!(energy_seeds::sod_state(&world), 2);
    assert!(destruction(&world) > 0);
    assert!(world.energy_seeds.len() > annihilation);

    let allenos = npc_here(&mut world, ALLENOS);
    talk(&mut world, allenos, "Stage1");
    appear_one(&mut world);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -245_800);
    pass(&mut world, 2);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -245_800);

    // Twelve hours: the doors shut and whoever is left is put out.
    energy_seeds::set_sod_state(&mut world, 1);
    appear_one(&mut world);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -248_717);
    assert_eq!(destruction(&world), 0);
    assert_eq!(world.energy_seeds.len(), annihilation);
    // And no one comes in by another way.
    game_loop::combat::death::teleport_player(&mut world, PLAYER, -245_800, 220_488, -12_112);
    appear_one(&mut world);
    pass(&mut world, 2);
    appear_one(&mut world);
    assert_eq!(pos_of(&world, PLAYER).unwrap().0, -248_717);
}

fn appear_one(world: &mut World) {
    game_loop::combat::death::handle_appearing(world, 1);
}

#[test]
fn a_seed_is_gathered_and_grows_again() {
    let (mut world, mut rx) = super::talking_island_tests::ti_world(95);
    energy_seeds::start(&mut world);
    let all = world.energy_seeds.len();
    let seed = living(&world, 18678)[0];
    let (x, y, z) = pos_of(&world, seed).unwrap();
    set_position(&mut world, PLAYER, (x + 30, y, z));
    drain(&mut rx);
    first_talk(&mut world, seed);
    // Two stones, and something bursts out.
    world.force_rolls([0, 0, 0, 0]);
    game_loop::quests::dispatch::notify_skill_see(
        &mut world,
        PLAYER,
        seed,
        18678,
        5780,
        1,
        &[seed],
        false,
    );
    world.clear_forced_rolls();
    assert_eq!(item_count(&world, PLAYER, 14016), 2);
    assert_eq!(world.energy_seeds.len(), all - 1);
    assert!(!world.npcs_with_id(18678).contains(&seed));
    // Never again from the same one.
    game_loop::quests::dispatch::notify_skill_see(
        &mut world,
        PLAYER,
        seed,
        18678,
        5780,
        1,
        &[seed],
        false,
    );
    assert_eq!(item_count(&world, PLAYER, 14016), 2);
    pass(&mut world, 661);
    assert_eq!(world.energy_seeds.len(), all);
}

#[test]
fn allenos_pays_for_tiat_and_for_her_garrison() {
    let (mut world, _rx) = super::talking_island_tests::ti_world(92);
    let allenos = npc_here(&mut world, ALLENOS);
    event(&mut world, allenos, Q777, "32526-03.htm");
    event(&mut world, allenos, Q779, "32526-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q777), 0);
    assert_eq!(quest_cond(&world, PLAYER, Q779), 0);
    set_level(&mut world, PLAYER, 95);
    for quest in [Q777, Q779] {
        talk(&mut world, allenos, quest);
        event(&mut world, allenos, quest, "32526-03.htm");
        assert_eq!(quest_cond(&world, PLAYER, quest), 1);
        // Not yet.
        event(&mut world, allenos, quest, "32526-06.html");
        assert_eq!(quest_cond(&world, PLAYER, quest), 1);
    }
    super::talking_island_tests::kill(&mut world, TIAT);
    assert_eq!(quest_cond(&world, PLAYER, Q777), 2);
    event(&mut world, allenos, Q777, "32526-06.html");
    assert_eq!(item_count(&world, PLAYER, CHARM), 100);
    for n in 1..=55 {
        let mob = npc_here(&mut world, 22536);
        world.force_rolls([0; 1]);
        game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, mob, 22536, false);
        world.clear_forced_rolls();
        assert_eq!(item_count(&world, PLAYER, TOTEM), n);
        assert_eq!(quest_cond(&world, PLAYER, Q779), if n < 50 { 1 } else { 2 });
    }
    event(&mut world, allenos, Q779, "32526-06.html");
    assert_eq!(item_count(&world, PLAYER, CHARM), 111);
    assert_eq!(item_count(&world, PLAYER, TOTEM), 0);
}
