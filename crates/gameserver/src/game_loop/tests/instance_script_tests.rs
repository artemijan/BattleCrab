//! The instance framework the class quests run through: `enterInstance` with
//! the template's conditions, the per-door `openStatus`, a spawn line's
//! `respawnTime`, and the duration clock (`setDuration` / `finishInstance`).
//! Driven against a made-up template.

use super::instance_zone_config_tests::instance_template;
use super::*;
use crate::game_loop::space::instances;
use data::instance_data::{EnterCondition, InstanceTemplate, TemplateDoor, TemplateSpawn};
use data::model::components::space::{InstanceDoorOpen, InstanceId};
use data::model::door::Door;
use network::server_packets::sm_ids;

const ZONE: i32 = 930;
const OTHER_ZONE: i32 = 931;
const PLAYER: i32 = 7101;
const MOB: i32 = 90_701;
const MIN_LEVEL: i32 = 12;
const OPEN_DOOR: i32 = 90_001;
const SHUT_DOOR: i32 = 90_002;

/// A world with two templates and a player of the lowest level [`ZONE`] takes.
/// `ZONE` runs 12 minutes, goes when it empties, has two doors shut by their
/// own template (it opens the first), and three [`MOB`]s that come back after
/// 7 seconds.
fn zone_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    for id in [OPEN_DOOR, SHUT_DOOR] {
        world
            .data
            .door_data
            .insert_for_test(test_door(id, data::door_data::DoorOpenMethod::None));
    }
    world
        .data
        .npc_data
        .insert_for_test(data::npc_data::default_template(MOB));
    let line = TemplateSpawn {
        npc_id: MOB,
        x: 5000,
        y: 5000,
        z: 100,
        heading: 0,
        count: 3,
        respawn_secs: 7,
        respawn_random_secs: 0,
        in_territory: false,
        parameters: Default::default(),
        minions: Vec::new(),
        spawn_animation: false,
    };
    let templates = &mut world.data.instance_templates;
    templates.insert_for_test(InstanceTemplate {
        duration_min: 12,
        empty_destroy_min: 0,
        conditions: vec![EnterCondition {
            kind: "Level".into(),
            params: [("min".to_string(), MIN_LEVEL.to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        }],
        doors: vec![
            TemplateDoor {
                id: OPEN_DOOR,
                open_by_default: Some(true),
            },
            TemplateDoor {
                id: SHUT_DOOR,
                open_by_default: None,
            },
        ],
        groups: vec![data::instance_data::SpawnGroup {
            name: "default".into(),
            spawn_by_default: true,
            territories: Vec::new(),
            banned_territories: Vec::new(),
            npcs: vec![line],
        }],
        ..instance_template(ZONE)
    });
    templates.insert_for_test(instance_template(OTHER_ZONE));
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    set_level(&mut world, PLAYER, MIN_LEVEL);
    (world, rx)
}

pub(super) fn door_open(world: &World, instance_id: i32, door_id: i32) -> bool {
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
/// world whose first door honours the template's `openStatus default="open"`.
#[test]
fn the_level_condition_gates_entry_and_the_world_opens_as_templated() {
    let (mut world, mut rx) = zone_world();
    set_level(&mut world, PLAYER, MIN_LEVEL - 1);
    drain(&mut rx);
    assert_eq!(instances::enter_instance(&mut world, PLAYER, 0, ZONE), None);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY
    ));
    assert_eq!(world.instances.world_count(ZONE), 0);

    set_level(&mut world, PLAYER, MIN_LEVEL);
    let id = instances::enter_instance(&mut world, PLAYER, 0, ZONE).expect("entered");
    assert_eq!(
        world
            .objects
            .get_component::<InstanceId>(&PLAYER)
            .map(|i| i.0),
        Some(id)
    );
    let pos = world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((pos.x, pos.y), (5000, 5000));
    assert!(door_open(&world, id, OPEN_DOOR), "openStatus default=open");
    assert!(
        !door_open(&world, id, SHUT_DOOR),
        "the door template's default"
    );
}

/// `enterInstance` sends a player back into the world that already lets them
/// in, and refuses a different template with SM 2105.
#[test]
fn an_allowed_player_reenters_their_world_and_no_other() {
    let (mut world, mut rx) = zone_world();
    let id = instances::enter_instance(&mut world, PLAYER, 0, ZONE).expect("entered");
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, 0, ZONE),
        Some(id)
    );
    assert_eq!(world.instances.world_count(ZONE), 1);

    drain(&mut rx);
    assert_eq!(
        instances::enter_instance(&mut world, PLAYER, 0, OTHER_ZONE),
        None
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON
    ));
}

/// With `empty="0"`, the last player out takes the world down.
#[test]
fn an_empty_zero_world_goes_when_its_last_player_leaves() {
    let (mut world, _rx) = zone_world();
    let id = instances::enter_instance(&mut world, PLAYER, 0, ZONE).expect("entered");
    instances::exit(&mut world, PLAYER);
    advance_ticks(&mut world, 1);
    assert!(world.instances.get(id).is_none());
}

/// A spawn line with a `respawnTime`: that long after its corpse decays the
/// NPC comes back into the same world, as the same object
/// (`Spawn.respawnNpc(oldNpc)`), listed once.
#[test]
fn an_instance_spawn_line_respawns_into_its_world() {
    let (mut world, _rx) = zone_world();
    let id = instances::enter_instance(&mut world, PLAYER, 0, ZONE).expect("entered");
    let mobs = |world: &World| -> Vec<i32> {
        world
            .instances
            .get(id)
            .unwrap()
            .npcs
            .iter()
            .copied()
            .filter(|&oid| {
                world.objects.contains_id(&oid)
                    && crate::game_loop::npc::npc_id_of(world, oid) == Some(MOB)
            })
            .collect()
    };
    let before = mobs(&world);
    assert_eq!(before.len(), 3);
    let victim = before[0];
    world
        .objects
        .get_component_mut::<Vitals>(&victim)
        .unwrap()
        .dead = true;
    crate::game_loop::npc::death::handle_npc_decay(&mut world, victim);
    assert_eq!(mobs(&world).len(), 2);
    advance_ticks(&mut world, 69);
    assert_eq!(mobs(&world).len(), 2, "not before the 7 seconds");
    advance_ticks(&mut world, 1);
    let after = mobs(&world);
    assert_eq!(after.len(), 3, "the line respawned");
    assert_eq!(after, before, "back under its own id");
    assert_eq!(
        world
            .objects
            .get_component::<InstanceId>(&victim)
            .map(|i| i.0),
        Some(id)
    );
}

/// `setDuration`: the instance is warned 5 minutes before its end (SM 2107)
/// and torn down at the end; `finishInstance(1)` warns at 1 and ends a minute
/// later.
#[test]
fn the_duration_clock_warns_then_destroys() {
    let (mut world, mut rx) = zone_world();
    let id = instances::enter_instance(&mut world, PLAYER, 0, ZONE).expect("entered");
    let warning = sm_ids::THIS_INSTANT_ZONE_WILL_BE_TERMINATED_IN_S1_MIN_YOU_WILL_BE_FORCED_OUT_OF_THE_DUNGEON_WHEN_THE_TIME_EXPIRES;
    let warnings = |rx: &mut UnboundedReceiver<bytes::Bytes>| -> Vec<Option<i32>> {
        drain(rx)
            .iter()
            .filter(|p| sysmsg_id(p) == Some(warning))
            .map(|p| sysmsg_int(p))
            .collect()
    };
    advance_ticks(&mut world, 7 * 600 - 1);
    assert_eq!(warnings(&mut rx), vec![], "more than 5 minutes left");
    advance_ticks(&mut world, 1);
    assert_eq!(warnings(&mut rx), vec![Some(5)]);
    instances::finish_instance(&mut world, id, 1);
    assert_eq!(warnings(&mut rx), vec![Some(1)]);
    advance_ticks(&mut world, 599);
    assert!(world.instances.get(id).is_some(), "not before the minute");
    advance_ticks(&mut world, 2);
    assert!(
        world.instances.get(id).is_none(),
        "a minute later, not at the end of the 12"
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
