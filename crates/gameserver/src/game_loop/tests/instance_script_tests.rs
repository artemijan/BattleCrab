//! The instance framework the class quests run through: `enterInstance` with
//! the template's conditions, the per-door `openStatus`, a spawn line's
//! `respawnTime`, and the duration clock (`setDuration` / `finishInstance`).
//! Driven against real Essence templates: the Training Zone (228, solo,
//! level 76, 60 minutes), the Additional Services Lab (190, no conditions,
//! `empty="0"`, a 60-second NPC line) and Kelbim's Fortress (1020, doors).

use super::*;
use crate::game_loop::space::instances;
use crate::model::components::space::{InstanceDoorOpen, InstanceId};
use crate::model::door::Door;
use crate::network::server_packets::sm_ids;

const TRAINING_ZONE: i32 = 228;
const SERVICES_LAB: i32 = 190;
const KELBIM: i32 = 1020;
const PLAYER: i32 = 7101;
const HERMIN: i32 = 34153;

fn instance_world() -> (World, tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, -111782, 231892, -3178);
    (world, rx)
}

fn door_open(world: &World, instance_id: i32, door_id: i32) -> bool {
    let inst = world.instances.get(instance_id).expect("instance");
    let oid = *inst
        .doors
        .iter()
        .find(|&&oid| world.objects.get_component::<Door>(&oid).unwrap().door_id == door_id)
        .expect("door copy");
    world
        .objects
        .get_component::<InstanceDoorOpen>(&oid)
        .unwrap()
        .0
}

/// `ConditionLevel`: below `min` the whole group gets SM 2097 and nothing is
/// created; at it, the player lands on the enter location inside a fresh
/// world.
#[test]
fn the_level_condition_gates_entry() {
    let (mut world, mut rx) = instance_world();
    set_level(&mut world, PLAYER, 75);
    drain(&mut rx);
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, 0, TRAINING_ZONE, &mut None),
        None
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY
    ));
    assert_eq!(world.instances.world_count(TRAINING_ZONE), 0);

    set_level(&mut world, PLAYER, 76);
    let id = instances::enter_instance(&mut world, PLAYER, 0, TRAINING_ZONE, &mut None)
        .expect("entered");
    assert_eq!(
        world
            .objects
            .get_component::<InstanceId>(&PLAYER)
            .map(|i| i.0),
        Some(id)
    );
    let pos = world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((pos.x, pos.y), (-49375, 17352));
}

/// The `<doorlist>` gives the world its own copy of every door, each in the
/// state its `openStatus` names — all six of Kelbim's are `close` (no Essence
/// instance opens a door by default).
#[test]
fn the_world_gets_its_own_doors_as_templated() {
    let (mut world, _rx) = instance_world();
    set_level(&mut world, PLAYER, 85);
    let id = instances::enter_instance(&mut world, PLAYER, 0, KELBIM, &mut None).expect("entered");
    assert_eq!(world.instances.get(id).unwrap().doors.len(), 6);
    for door in [18190002, 18190004, 18190006, 18190008, 18190010, 18190012] {
        assert!(
            !door_open(&world, id, door),
            "{door}: openStatus default=close"
        );
    }
}

/// `enterInstance` sends a player back into the world that already lets them
/// in, and refuses a different template with SM 2105.
#[test]
fn an_allowed_player_reenters_their_world_and_no_other() {
    let (mut world, mut rx) = instance_world();
    set_level(&mut world, PLAYER, 80);
    let id = instances::enter_instance(&mut world, PLAYER, 0, TRAINING_ZONE, &mut None)
        .expect("entered");
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, 0, TRAINING_ZONE, &mut None),
        Some(id)
    );
    assert_eq!(world.instances.world_count(TRAINING_ZONE), 1);

    drain(&mut rx);
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, 0, SERVICES_LAB, &mut None),
        None
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_ENTER_AS_C1_IS_IN_ANOTHER_INSTANCE_ZONE
    ));
}

/// The Lab has `empty="0"`: the last player out takes the world down.
#[test]
fn an_empty_zero_world_goes_when_its_last_player_leaves() {
    let (mut world, _rx) = instance_world();
    let id =
        instances::enter_instance(&mut world, PLAYER, 0, SERVICES_LAB, &mut None).expect("entered");
    instances::exit(&mut world, PLAYER);
    advance_ticks(&mut world, 1);
    assert!(world.instances.get(id).is_none());
}

/// Hermin's line carries `respawnTime="60sec"`: after the corpse decays the
/// NPC comes back into the same world.
#[test]
fn an_instance_spawn_line_respawns_into_its_world() {
    let (mut world, _rx) = instance_world();
    let id =
        instances::enter_instance(&mut world, PLAYER, 0, SERVICES_LAB, &mut None).expect("entered");
    let hermins = |world: &World| -> Vec<i32> {
        world
            .instances
            .get(id)
            .unwrap()
            .npcs
            .iter()
            .copied()
            .filter(|&oid| {
                world.objects.contains_id(&oid)
                    && crate::game_loop::npc::npc_id_of(world, oid) == Some(HERMIN)
            })
            .collect()
    };
    let before = hermins(&world);
    assert_eq!(before.len(), 1);
    let victim = before[0];
    world
        .objects
        .get_component_mut::<Vitals>(&victim)
        .unwrap()
        .dead = true;
    crate::game_loop::npc::handle_npc_decay(&mut world, victim);
    assert!(hermins(&world).is_empty());
    advance_ticks(&mut world, 599);
    assert!(hermins(&world).is_empty(), "not before the minute");
    advance_ticks(&mut world, 2);
    let after = hermins(&world);
    assert_eq!(after.len(), 1, "the line respawned");
    let fresh = *after.iter().find(|oid| !before.contains(oid)).unwrap();
    assert_eq!(
        world
            .objects
            .get_component::<InstanceId>(&fresh)
            .map(|i| i.0),
        Some(id)
    );
}

/// `setDuration`: the Training Zone runs 60 minutes, warned at 5 (SM 2107) and torn down
/// at the end; `finishInstance(1)` warns at 1 and ends a minute later.
#[test]
fn the_duration_clock_warns_then_destroys() {
    let (mut world, mut rx) = instance_world();
    set_level(&mut world, PLAYER, 80);
    let id = instances::enter_instance(&mut world, PLAYER, 0, TRAINING_ZONE, &mut None)
        .expect("entered");
    drain(&mut rx);
    advance_ticks(&mut world, 55 * 600);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES
    ));
    instances::finish_instance(&mut world, id, 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES
    ));
    advance_ticks(&mut world, 599);
    assert!(world.instances.get(id).is_some(), "not before the minute");
    advance_ticks(&mut world, 2);
    assert!(
        world.instances.get(id).is_none(),
        "the old 60-minute clock is gone too"
    );
    assert_eq!(
        world
            .objects
            .get_component::<InstanceId>(&PLAYER)
            .map(|i| i.0),
        None,
        "the player was put out"
    );
}
