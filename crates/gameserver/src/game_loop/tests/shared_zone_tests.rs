//! Kelbim's Fortress and the Pagan Temple: the managers' permanent
//! instances built at load, the shared zones' entry from the window, and
//! the weekly close and reopen.

use super::*;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::space::{instances, timed_hunting};
use crate::model::components::space::InstanceDoorOpen;
use crate::scheduler::ScheduledTask;
use crate::scripts::{kelbim_fortress_manager as kelbim, pagan_temple_manager as pagan};

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);

/// A level-90 player in Giran, after the managers' `onLoad`.
fn loaded() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::timed_hunting::TimedHunting),
        Arc::new(kelbim::KelbimFortressManager),
        Arc::new(pagan::PaganTempleManager),
    ]));
    crate::game_loop::quests::dispatch::notify_load(&mut world);
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level(&mut world, PLAYER, 90);
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 1_000_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    (world, rx)
}

fn enter_zone(world: &mut World, zone_id: i32) {
    timed_hunting::handle_enter(world, 1, &zone_id.to_le_bytes());
    handle_appearing(world, 1);
}

fn door_open(world: &World, instance_id: i32, door_id: i32) -> bool {
    world
        .instances
        .get(instance_id)
        .unwrap()
        .doors
        .iter()
        .find(|oid| {
            world
                .objects
                .get_component::<crate::model::door::Door>(oid)
                .is_some_and(|d| d.door_id == door_id)
        })
        .and_then(|oid| world.objects.get_component::<InstanceDoorOpen>(oid))
        .unwrap()
        .0
}

/// Jump to the tick a shared task fires on and run it.
fn fire(world: &mut World, task: &str) {
    let at = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter_map(|(at, t)| match t {
            ScheduledTask::ScriptTimer { event, .. } if event == task => Some(at),
            _ => None,
        })
        .max()
        .expect(task);
    world.tick = at - 1;
    advance_ticks(world, 1);
}

#[test]
fn load_builds_both_permanent_instances() {
    let (world, _rx) = loaded();
    let late_friday =
        crate::scripts::shared_zone::is_friday_from(crate::scripts::shared_zone::now(), 22);
    let k = world
        .instances
        .get(1020)
        .expect("Kelbim's Fortress is 1020");
    assert_eq!(k.template_id, 1020);
    assert_eq!(
        world.instances.status(1020),
        if late_friday {
            kelbim::KELBIM_FIRST
        } else {
            kelbim::NORMAL
        }
    );
    // Opened by going NORMAL, then shut again by `onInstanceCreated`.
    assert!(!door_open(&world, 1020, 18190002));
    assert!(world.script_timers.has_shared("DE_ACTIVE_ZONE 1020"));

    assert_eq!(world.instances.get(1021).unwrap().template_id, 1021);
    assert!(door_open(&world, 1021, 19160010));
    assert!(world.script_timers.has_shared("DE_ACTIVE_ZONE 1021"));
    assert!(!instances::npcs_of_group(&world, 1021, "hall_no_prime_02").is_empty());
}

#[test]
fn the_window_takes_the_player_to_the_zone_entrance_in_the_shared_world() {
    let (mut world, _rx) = loaded();
    enter_zone(&mut world, 27);
    assert_eq!(instance_of(&world, PLAYER), 1020);
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    let zone = world
        .data
        .timed_hunting_zones
        .get(27)
        .unwrap()
        .enter_location;
    assert_eq!((p.x, p.y), (zone.0, zone.1));
    assert_eq!(
        crate::game_loop::character::inventory::adena(&world, PLAYER),
        1_000_000 - 10_000
    );
    assert_eq!(world.instances.allowed_instance_of(PLAYER), None);

    // A second instance created later does not take a permanent id.
    let other = instances::create_from_template(&mut world, 228, 0).unwrap();
    assert!(other != 1020 && other != 1021);
}

#[test]
fn closing_ejects_despawns_and_arms_the_reopening() {
    let (mut world, _rx) = loaded();
    enter_zone(&mut world, 28);
    assert_eq!(instance_of(&world, PLAYER), 1021);
    fire(&mut world, "DE_ACTIVE_ZONE 1021");
    assert_eq!(world.instances.status(1021), pagan::CLOSED);
    handle_appearing(&mut world, 1);
    assert_eq!(instance_of(&world, PLAYER), 0, "ejected");
    assert!(!door_open(&world, 1021, 19160010));
    assert!(instances::npcs_of_group(&world, 1021, "hall_no_prime_02").is_empty());
    assert!(world.script_timers.has_shared("ACTIVE_ZONE 1021"));
    assert!(!world.script_timers.has_shared("DE_ACTIVE_ZONE 1021"));
    assert!(
        !world
            .script_timers
            .has_shared("TASK_ELITE_MONSTER_SPAWN_01 1021")
    );

    // Sent in while closed: the fee is paid, then the temple ejects.
    let paid = crate::game_loop::character::inventory::adena(&world, PLAYER);
    enter_zone(&mut world, 28);
    assert_eq!(instance_of(&world, PLAYER), 0);
    assert_eq!(
        crate::game_loop::character::inventory::adena(&world, PLAYER),
        paid - 10_000
    );

    fire(&mut world, "ACTIVE_ZONE 1021");
    assert_ne!(world.instances.status(1021), pagan::CLOSED);
    assert!(door_open(&world, 1021, 19160010));
    assert!(!instances::npcs_of_group(&world, 1021, "hall_no_prime_02").is_empty());
}

#[test]
fn friday_brings_the_first_hall_elites_and_then_kelbim() {
    let (mut world, _rx) = loaded();
    if world.instances.status(1021) == pagan::ANDREAS_BOSS {
        return; // Already Friday night: covered by the load.
    }
    if world
        .script_timers
        .has_shared("TASK_ELITE_MONSTER_SPAWN_01 1021")
    {
        fire(&mut world, "TASK_ELITE_MONSTER_SPAWN_01 1021");
    }
    assert!(!instances::npcs_of_group(&world, 1021, "hall_prime_01").is_empty());
    assert!(instances::npcs_of_group(&world, 1021, "hall_no_prime_01").is_empty());

    fire(&mut world, "SPAWN_KELBIM 1020");
    assert_eq!(world.instances.status(1020), kelbim::KELBIM_FIRST);
    assert!(door_open(&world, 1020, 18190002));
}
