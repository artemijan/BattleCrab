//! Kelbim's Fortress content: the teleport devices and Kelbim's two forms,
//! driven by `Instance.setStatus` as their listeners expect.

use super::*;
use crate::game_loop::combat::death::handle_appearing;
use crate::game_loop::helpers::instance_of;
use crate::game_loop::quests::dispatch::{InstanceEvent, notify_instance};
use crate::game_loop::space::timed_hunting;
use crate::model::components::player::{AdminFlags, LastFolkNpc};
use crate::scripts::kelbim_fortress_manager as kelbim;

const PLAYER: i32 = 4001;
/// Inside `giran_town_peace1`.
const GIRAN: (i32, i32, i32) = (78000, 148000, -3500);
const FORTRESS: i32 = 1020;

/// A level-90 player inside the fortress through zone 27, 10M adena left.
fn inside() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    world.quests = Arc::new(crate::game_loop::quests::QuestRegistry::new(vec![
        Arc::new(crate::scripts::timed_hunting::TimedHunting),
        Arc::new(kelbim::KelbimFortressManager),
        Arc::new(crate::scripts::kelbim_fortress_npc_action::KelbimFortressNpcAction),
        Arc::new(crate::scripts::kelbim_raid::KelbimFortressKelbimFirst),
        Arc::new(crate::scripts::kelbim_raid::KelbimFortressKelbimSecond),
        Arc::new(crate::scripts::kelbim_raid::KelbimFortressKelbimGuards),
    ]));
    crate::game_loop::quests::dispatch::notify_load(&mut world);
    let (x, y, z) = GIRAN;
    let rx = ingame_player(&mut world, 1, PLAYER, x, y, z);
    set_level(&mut world, PLAYER, 90);
    // 10M left after the window's 10,000.
    give_item(&mut world, PLAYER, 0x7300_0001, 57, 10_010_000);
    zones::revalidate_zone(&mut world, PLAYER, true);
    timed_hunting::handle_enter(&mut world, 1, &27i32.to_le_bytes());
    handle_appearing(&mut world, 1);
    assert_eq!(instance_of(&world, PLAYER), FORTRESS);
    (world, rx)
}

fn adena(world: &World) -> i64 {
    crate::game_loop::character::inventory::adena(world, PLAYER)
}

fn npc_of(world: &World, npc_id: i32) -> Option<i32> {
    world
        .instances
        .get(FORTRESS)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .find(|&o| {
            world.objects.has_component::<crate::model::npc::Npc>(&o)
                && crate::game_loop::npc::npc_id_of(world, o) == Some(npc_id)
        })
}

/// Stand by `npc_id`, read its first-talk page.
fn talk(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, npc_id: i32) -> String {
    let npc = npc_of(world, npc_id).expect("device");
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (p.x + 50, p.y, p.z);
    world.objects.add_components(&PLAYER, LastFolkNpc(npc));
    drain(rx);
    crate::game_loop::quests::notify_first_talk(world, 1, PLAYER, npc, npc_id);
    served_html(rx).expect("html")
}

fn bypass(world: &mut World, option: i32) {
    crate::game_loop::client::bypass::handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!(
            "Script KelbimFortressNpcAction TELEPORT_ME_TO {option}"
        )),
    );
    handle_appearing(world, 1);
}

fn pos(world: &World) -> (i32, i32) {
    let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
    (p.x, p.y)
}

/// `Instance.setStatus`: the parameter and every status listener.
fn set_status(world: &mut World, status: i32) {
    world.instances.set_status(FORTRESS, status);
    notify_instance(world, InstanceEvent::StatusChange(status), FORTRESS, 0);
}

#[test]
fn the_courtyard_device_sells_the_fortress_stops() {
    let (mut world, mut rx) = inside();
    if world.instances.status(FORTRESS) != kelbim::NORMAL {
        return; // Friday night: the load already moved on.
    }
    let html = talk(&mut world, &mut rx, 18828);
    assert!(html.contains("Fortress Bridge - 200,000 adena"), "{html}");
    bypass(&mut world, 1);
    assert_eq!(pos(&world), (-52264, 47672));
    assert_eq!(adena(&world), 10_000_000 - 200_000);
    assert_eq!(instance_of(&world, PLAYER), FORTRESS);

    // The roof before the second form ejects.
    talk(&mut world, &mut rx, 18828);
    bypass(&mut world, 3);
    assert_eq!(instance_of(&world, PLAYER), 0);
}

#[test]
fn the_roof_device_charges_by_teleport_overload() {
    let (mut world, mut rx) = inside();
    set_status(&mut world, kelbim::KELBIM_SECOND);
    let html = talk(&mut world, &mut rx, 18829);
    assert!(
        html.contains("Teleport to the center of the roof"),
        "{html}"
    );
    bypass(&mut world, 1);
    assert_eq!(pos(&world), (-55374, 59126));
    assert_eq!(adena(&world), 10_000_000, "the first is free");
    assert!(abnormal::has_buff(&world, PLAYER, 48690));

    talk(&mut world, &mut rx, 18829);
    bypass(&mut world, 0);
    assert_eq!(pos(&world), (-54707, 60038));
    assert_eq!(adena(&world), 10_000_000 - 2_650_000);
}

#[test]
fn kelbim_goes_to_the_roof_and_dies_there() {
    let (mut world, _rx) = inside();
    set_status(&mut world, kelbim::KELBIM_FIRST);
    let first = npc_of(&world, 29206).expect("Kelbim");
    assert!(
        world
            .objects
            .get_component::<AdminFlags>(&first)
            .is_some_and(|f| f.undying)
    );
    // Undying: a killing blow leaves him at 1 HP.
    let max = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&first)
        .unwrap()
        .max_hp;
    crate::game_loop::combat::npc_receive_damage(
        &mut world,
        first,
        PLAYER,
        f64::from(max) * 2.0,
        Default::default(),
    );
    assert!(!crate::game_loop::helpers::is_dead(&world, first));
    assert!(
        world.script_timers.has_shared("KELBIM_CHECK_STATUS 1020"),
        "the attack starts the think"
    );

    // Below 40 % each beat flips a coin for the roof.
    for _ in 0..100 {
        advance_ticks(&mut world, 20);
        if world.instances.status(FORTRESS) == kelbim::KELBIM_SECOND {
            break;
        }
    }
    assert_eq!(world.instances.status(FORTRESS), kelbim::KELBIM_SECOND);
    assert_eq!(npc_of(&world, 29206), None);
    assert!(
        world
            .instances
            .get_var(FORTRESS, kelbim::VARIABLE_KELBIM_GUARD_STATUS)
            >= 1,
        "a guard came at the first beat"
    );
    assert!(
        !world.script_timers.has_shared("KELBIM_CHECK_STATUS 1020"),
        "the manager stopped the think"
    );

    let second = npc_of(&world, 29205).expect("Enraged Kelbim");
    crate::game_loop::quests::dispatch::notify_kill(&mut world, PLAYER, second, 29205, false);
    assert_eq!(world.instances.status(FORTRESS), kelbim::KELBIM_DEAD);
    assert_eq!(npc_of(&world, 29205), None);
}
